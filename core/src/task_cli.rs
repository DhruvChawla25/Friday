// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! `fridayd task add | list | show | cancel`: the command line over the task
//! store. Returns the text to print so it can be tested without a terminal.

use crate::tasks::{Error, State, Store, Task};

pub const USAGE: &str = "USAGE:
  fridayd task add \"<request>\"
  fridayd task list [--json]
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
            let tasks = store.list().map_err(err)?;
            if json {
                return Ok(to_json(&tasks));
            }
            if tasks.is_empty() {
                return Ok("No tasks yet. Add one with: fridayd task add \"<request>\"\n".into());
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
            Ok(if json { to_json(&task) } else { detail(&task) })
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
