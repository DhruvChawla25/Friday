// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! `fridayd task add | list | show | cancel`: the command line over the task
//! store. Returns the text to print so it can be tested without a terminal.

use crate::tasks::{Error, State, Store, Task};

pub const USAGE: &str = "USAGE:
  fridayd task add \"<request>\"
  fridayd task list [--state <state>] [--limit N] [--json]
  fridayd task show <id> [--json]
  fridayd task cancel <id>
  fridayd task retry <id>
";

/// Runs one `task` subcommand. `args` excludes `task` itself and `--json`.
pub fn run(store: &Store, args: &[String], json: bool, now: i64) -> Result<String, String> {
    let sub = args.first().map(String::as_str);
    let id = || -> Result<i64, String> {
        args.get(1)
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| format!("expected a task id\n{USAGE}"))
    };
    let err = |e: Error| e.to_string();
    match sub {
        Some("add") => {
            let request = args[1..].join(" ");
            let task = store.add(&request, now).map_err(err)?;
            Ok(if json {
                to_json(&task)
            } else {
                format!("Added task {}: {}\n", task.id, task.request)
            })
        }
        Some("list") => {
            let mut state = None;
            let mut limit = None;
            let mut it = args[1..].iter();
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--state" => {
                        let v = it.next().map(String::as_str).unwrap_or("");
                        state = Some(State::parse(v).ok_or_else(|| {
                            let all: Vec<&str> = State::ALL.iter().map(|s| s.as_str()).collect();
                            format!("unknown state \"{v}\"; use one of: {}", all.join(", "))
                        })?);
                    }
                    "--limit" => {
                        limit = Some(
                            it.next()
                                .and_then(|v| v.parse::<usize>().ok())
                                .filter(|n| *n > 0)
                                .ok_or("--limit needs a positive number")?,
                        );
                    }
                    other => return Err(format!("unknown option {other}\n{USAGE}")),
                }
            }
            let mut tasks: Vec<Task> = store
                .list()
                .map_err(err)?
                .into_iter()
                .filter(|t| state.is_none_or(|s| t.state == s))
                .collect();
            if let Some(n) = limit {
                tasks.truncate(n);
            }
            if json {
                return Ok(to_json(&tasks));
            }
            if tasks.is_empty() {
                return Ok(if state.is_some() {
                    "No tasks match that filter.\n".into()
                } else {
                    "No tasks yet. Add one with: fridayd task add \"<request>\"\n".into()
                });
            }
            let mut out = format!(
                "{:<5} {:<16} {:<12} {}\n",
                "ID", "STATE", "AGENT", "REQUEST"
            );
            for t in &tasks {
                out.push_str(&format!(
                    "{:<5} {:<16} {:<12} {}\n",
                    t.id,
                    t.state.as_str(),
                    t.agent.as_deref().unwrap_or("-"),
                    short(&t.request, 60)
                ));
            }
            Ok(out)
        }
        Some("show") => {
            let task = store.get(id()?).map_err(err)?;
            Ok(if json {
                to_json(&task)
            } else {
                let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
                let mut text = detail(&task);
                text.push_str(&cost_line(store, task.id));
                if let Some(home) = home {
                    text.push_str(&log_section(&crate::runner::task_dir(&home, task.id)));
                }
                text
            })
        }
        Some("cancel") => {
            let task = store.cancel(id()?, now).map_err(err)?;
            Ok(format!("Cancelled task {}.\n", task.id))
        }
        Some("retry") => {
            let old = store.get(id()?).map_err(err)?;
            if !matches!(old.state, State::Failed | State::Cancelled) {
                return Err(format!(
                    "task {} is {}; only failed or cancelled tasks can be retried",
                    old.id,
                    old.state.as_str()
                ));
            }
            let task = store.add(&old.request, now).map_err(err)?;
            Ok(format!(
                "Task {} queued again as task {} (task {} stays for the record).\n",
                old.id, task.id, old.id
            ))
        }
        _ => Err(USAGE.into()),
    }
}

fn detail(t: &Task) -> String {
    format!(
        "Task {}\n  request: {}\n  state:   {}\n  agent:   {}\n  created: {}\n  updated: {}\n  result:  {}\n",
        t.id,
        t.request,
        t.state.as_str(),
        t.agent.as_deref().unwrap_or("-"),
        t.created,
        t.updated,
        t.result.as_deref().unwrap_or("-"),
    )
}

/// "  cost:    $0.09" when the AI reported a cost for this task.
fn cost_line(store: &Store, id: i64) -> String {
    match crate::spending::Ledger::new(store).and_then(|l| l.task_total(id)) {
        Ok(usd) if usd > 0.0 => format!("  cost:    ${usd:.2}\n"),
        _ => String::new(),
    }
}

/// The last `n` readable lines of a task's output: Friday's own runner lines
/// and Claude Code's raw JSON are left out; assistant text is kept.
pub fn log_tail(log: &str, n: usize) -> Vec<String> {
    let lines: Vec<String> = log
        .lines()
        .filter_map(crate::output::live_text)
        .map(|l| l.trim_end().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    lines[lines.len().saturating_sub(n)..].to_vec()
}

/// "  output (last lines):" plus the tail, or nothing when there is no log.
fn log_section(task_dir: &std::path::Path) -> String {
    let Ok(log) = std::fs::read_to_string(task_dir.join(crate::runner::LOG_FILE)) else {
        return String::new();
    };
    let tail = log_tail(&crate::redact::redact(&log, &[]), 15);
    if tail.is_empty() {
        return String::new();
    }
    let mut out = String::from("  output (last lines):\n");
    for l in tail {
        out.push_str(&format!("    {}\n", short(&l, 120)));
    }
    out
}

fn short(text: &str, max: usize) -> String {
    let line = text.lines().next().unwrap_or("");
    if line.chars().count() <= max && !text.contains('\n') {
        return line.to_string();
    }
    let cut: String = line.chars().take(max.saturating_sub(1)).collect();
    format!("{cut}…")
}

fn to_json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string_pretty(value).expect("serialisable") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn add_list_show_cancel() {
        let store = Store::in_memory().unwrap();
        assert!(
            run(&store, &args(&["list"]), false, 1)
                .unwrap()
                .starts_with("No tasks yet")
        );
        let out = run(&store, &args(&["add", "fix", "the", "bug"]), false, 1).unwrap();
        assert_eq!(out, "Added task 1: fix the bug\n");
        let list = run(&store, &args(&["list"]), false, 2).unwrap();
        assert!(list.lines().nth(1).unwrap().contains("queued"));
        let show = run(&store, &args(&["show", "1"]), false, 2).unwrap();
        assert!(show.contains("request: fix the bug"));
        assert_eq!(
            run(&store, &args(&["cancel", "1"]), false, 3).unwrap(),
            "Cancelled task 1.\n"
        );
        assert!(
            run(&store, &args(&["cancel", "1"]), false, 4)
                .unwrap_err()
                .contains("cannot go from cancelled")
        );
    }

    #[test]
    fn retry_requeues_failed_or_cancelled_tasks_only() {
        let store = Store::in_memory().unwrap();
        run(&store, &args(&["add", "build", "the", "site"]), false, 1).unwrap();
        assert!(
            run(&store, &args(&["retry", "1"]), false, 2)
                .unwrap_err()
                .contains("only failed or cancelled")
        );
        run(&store, &args(&["cancel", "1"]), false, 3).unwrap();
        assert_eq!(
            run(&store, &args(&["retry", "1"]), false, 4).unwrap(),
            "Task 1 queued again as task 2 (task 1 stays for the record).\n"
        );
        let new = store.get(2).unwrap();
        assert_eq!(
            (new.state, new.request.as_str()),
            (State::Queued, "build the site")
        );
        assert_eq!(store.get(1).unwrap().state, State::Cancelled);
        assert_eq!(
            run(&store, &args(&["retry", "9"]), false, 5).unwrap_err(),
            "no task 9"
        );
    }

    #[test]
    fn log_tail_keeps_only_readable_lines() {
        let log = "== friday: starting /bin/claude (5 args)\n\
            {\"type\":\"system\",\"subtype\":\"init\"}\n\
            {\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"Built it.\"}]}}\n\
            plain line 1\n\n\
            == friday: exited with exit status: 0\n";
        assert_eq!(log_tail(log, 15), vec!["Built it.", "plain line 1"]);
        assert_eq!(log_tail(log, 1), vec!["plain line 1"]);
        let many: String = (0..40).map(|i| format!("line {i}\n")).collect();
        let tail = log_tail(&many, 15);
        assert_eq!((tail.len(), tail[0].as_str()), (15, "line 25"));
    }

    #[test]
    fn log_section_reads_the_task_folder_and_masks_secrets() {
        let dir = std::env::temp_dir().join(format!("friday-tail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(log_section(&dir), "");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(crate::runner::LOG_FILE),
            "done\ntoken ghp_0123456789abcdefABCDEF0123456789abcd\n",
        )
        .unwrap();
        let text = log_section(&dir);
        assert!(text.starts_with("  output (last lines):\n    done\n"));
        assert!(text.contains("[secret]") && !text.contains("ghp_0123"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_filters_by_state_and_limit() {
        let store = Store::in_memory().unwrap();
        for r in ["one", "two", "three"] {
            run(&store, &args(&["add", r]), false, 1).unwrap();
        }
        run(&store, &args(&["cancel", "2"]), false, 2).unwrap();
        let cancelled = run(&store, &args(&["list", "--state", "cancelled"]), false, 3).unwrap();
        assert_eq!(cancelled.lines().count(), 2, "{cancelled}");
        assert!(cancelled.contains("two") && !cancelled.contains("three"));
        let newest = run(&store, &args(&["list", "--limit", "1"]), false, 3).unwrap();
        assert!(newest.contains("three") && !newest.contains("one"));
        let queued = run(&store, &args(&["list", "--state", "queued"]), true, 3).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&queued)
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            2
        );
        let none = run(&store, &args(&["list", "--state", "failed"]), false, 3).unwrap();
        assert_eq!(none, "No tasks match that filter.\n");
        assert!(
            run(&store, &args(&["list", "--state", "bogus"]), false, 3)
                .unwrap_err()
                .contains("use one of")
        );
        assert!(run(&store, &args(&["list", "--limit", "0"]), false, 3).is_err());
        assert!(run(&store, &args(&["list", "--wat"]), false, 3).is_err());
    }

    #[test]
    fn show_includes_the_cost_when_known() {
        let store = Store::in_memory().unwrap();
        run(&store, &args(&["add", "x"]), false, 1).unwrap();
        run(&store, &args(&["add", "y"]), false, 1).unwrap();
        crate::spending::Ledger::new(&store)
            .unwrap()
            .record(Some(1), "claude-code", Some(0.0904), 2)
            .unwrap();
        assert!(
            run(&store, &args(&["show", "1"]), false, 3)
                .unwrap()
                .contains("  cost:    $0.09\n")
        );
        assert!(
            !run(&store, &args(&["show", "2"]), false, 3)
                .unwrap()
                .contains("cost:")
        );
    }

    #[test]
    fn json_output() {
        let store = Store::in_memory().unwrap();
        run(&store, &args(&["add", "x"]), false, 1).unwrap();
        let out = run(&store, &args(&["show", "1"]), true, 1).unwrap();
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["state"], "queued");
        let list: serde_json::Value =
            serde_json::from_str(&run(&store, &args(&["list"]), true, 1).unwrap()).unwrap();
        assert_eq!(list.as_array().unwrap().len(), 1);
    }

    #[test]
    fn bad_input_gives_usage_or_reason() {
        let store = Store::in_memory().unwrap();
        assert!(run(&store, &[], false, 1).unwrap_err().contains("USAGE"));
        assert!(
            run(&store, &args(&["show"]), false, 1)
                .unwrap_err()
                .contains("task id")
        );
        assert!(run(&store, &args(&["show", "abc"]), false, 1).is_err());
        assert_eq!(
            run(&store, &args(&["show", "9"]), false, 1).unwrap_err(),
            "no task 9"
        );
        assert_eq!(
            run(&store, &args(&["add"]), false, 1).unwrap_err(),
            "the request is empty"
        );
    }

    #[test]
    fn task_survives_restart() {
        let dir = std::env::temp_dir().join(format!("friday-task-cli-{}", std::process::id()));
        let path = dir.join("core.db");
        {
            let store = Store::open(&path).unwrap();
            run(&store, &args(&["add", "deploy the site"]), false, 1).unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert!(
            run(&store, &args(&["show", "1"]), false, 2)
                .unwrap()
                .contains("deploy the site")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn long_requests_are_shortened_in_list() {
        assert_eq!(short("abc", 5), "abc");
        assert_eq!(short("abcdefgh", 5), "abcd…");
        assert_eq!(short("line one\nline two", 60), "line one…");
    }
}
