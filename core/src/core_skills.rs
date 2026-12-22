// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Skills the model can pick that Core already had as `fridayd` commands: the
//! briefing, tasks, AI limits, the server, your own apps and study mode.
//! [`crate::mac_actions::perform`] asks here first.

use crate::agents::DetectedAgent;
use crate::appctl::{self, Ctl};
use crate::apps::{self, Action, App};
use crate::limits::{self, Limit};
use crate::tasks::{State, Store, Task};
use crate::{agents, briefing, planner, remote, server_info, status, study, summary};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

const DAY: i64 = 86_400;
/// The app stops waiting after 30 seconds, and starting an app can take longer.
const REPLY_WITHIN: Duration = Duration::from_secs(20);

/// Does it, and returns the line for you. `None`: not one of these skills.
pub fn perform(skill: &str, args: &Value) -> Option<Result<String, String>> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let now = limits::now();
    let text = |name: &str| args[name].as_str().map(str::trim).unwrap_or_default();
    let tasks = || {
        let path = std::env::var_os("FRIDAY_DB")
            .map(PathBuf::from)
            .unwrap_or_else(crate::tasks::default_db_path);
        Store::open(&path)
            .and_then(|s| s.list())
            .map_err(|e| e.to_string())
    };
    let installed = || agents::detect(&agents::Environment::from_system());
    let with_limits = || -> Vec<(DetectedAgent, Limit)> {
        let limit = |a: &DetectedAgent| limits::for_agent(a.id, &home, now);
        installed()
            .into_iter()
            .map(|a| (a.clone(), limit(&a)))
            .collect()
    };
    Some(match skill {
        "briefing" => tasks().map(|list| {
            let found = with_limits();
            let lines: Vec<summary::LimitLine> = found
                .iter()
                .filter(|(_, limit)| *limit != Limit::Unknown)
                .map(|(a, limit)| summary::LimitLine {
                    name: a.name,
                    limit,
                })
                .collect();
            let exams = std::fs::read_to_string(planner::default_file()).unwrap_or_default();
            let text = briefing::build(&list, &lines, &planner::parse(&exams).0, now);
            // The app has its own approve button.
            text.replace(" (fridayd approvals)", "").trim().to_string()
        }),
        "tasks_list" => tasks().map(|list| tasks_text(&list, now)),
        "usage" => usage(text("agent"), &with_limits()),
        "agents_list" => Ok(agents_text(&installed())),
        "server_status" => Ok(match remote::configured() {
            None => "No Friday server is set up. Run: fridayd server connect <address>".into(),
            Some(server) => {
                let address = format!("{}:{}", server.host, server.port);
                let info = server.info().ok();
                server_info::render(&address, info.as_ref()).trim().into()
            }
        }),
        "study_mode" => study_mode(&study::default_flag(), args, now),
        "my_app" => {
            let listed = std::fs::read_to_string(apps::default_file()).unwrap_or_default();
            my_app(
                &apps::parse(&listed).0,
                text("app"),
                text("action"),
                &|app, action| in_time(app.clone(), action, Ctl::standard(), REPLY_WITHIN),
                &open,
            )
        }
        _ => return None,
    })
}

/// Opens an address from your app list in the browser.
fn open(address: &str) -> Result<(), String> {
    crate::models::run_with_timeout(
        Path::new("/usr/bin/open"),
        &[address],
        Duration::from_secs(5),
    )
    .map(|_| ())
    .ok_or("macOS could not open it.".into())
}

/// Unfinished tasks first, then what ended in the last day.
fn tasks_text(tasks: &[Task], now: i64) -> String {
    const SHOWN: usize = 10;
    let (ended, open): (Vec<&Task>, Vec<&Task>) = tasks.iter().partition(|t| t.state.is_final());
    let mut ended: Vec<&Task> = ended
        .into_iter()
        .filter(|t| t.updated >= now - DAY)
        .collect();
    ended.sort_by_key(|t| std::cmp::Reverse(t.updated));
    if open.is_empty() && ended.is_empty() {
        return "No tasks right now, and none finished in the last day.".into();
    }
    let mut out = format!(
        "{} open, {} done in the last day.",
        open.len(),
        ended.iter().filter(|t| t.state == State::Done).count()
    );
    let all: Vec<&Task> = open.into_iter().chain(ended).collect();
    for t in all.iter().take(SHOWN) {
        let mut request = t.request.split_whitespace().collect::<Vec<_>>().join(" ");
        if let Some((cut, _)) = request.char_indices().nth(60) {
            request.truncate(cut);
            request.push('…');
        }
        let state = t.state.as_str().replace('_', " ");
        out.push_str(&format!("\n• {} {state}: {request}", t.id));
    }
    if all.len() > SHOWN {
        out.push_str(&format!("\nand {} more", all.len() - SHOWN));
    }
    out
}

/// Which AI "claude" or "gemini" means; empty means all.
fn usage(asked: &str, found: &[(DetectedAgent, Limit)]) -> Result<String, String> {
    let asked = asked.to_lowercase().replace(' ', "-");
    let all = asked.is_empty() || asked == "all";
    let lines: Vec<String> = found
        .iter()
        .filter(|(a, _)| all || a.id == asked || a.id.split('-').next() == Some(asked.as_str()))
        .map(|(a, limit)| match limit {
            Limit::Known { .. } => format!("{}: {} used.", a.name, status::limit_text(limit)),
            Limit::Unlimited => format!("{}: no limit, it runs on this Mac.", a.name),
            Limit::Unknown => format!("{}: I cannot read its limit on this Mac.", a.name),
        })
        .collect();
    match (lines.is_empty(), all) {
        (false, _) => Ok(lines.join("\n")),
        (true, true) => Ok("I found no AI agents on this Mac.".into()),
        (true, false) => Err(format!("I found no AI called {asked} on this Mac.")),
    }
}

fn agents_text(found: &[DetectedAgent]) -> String {
    if found.is_empty() {
        return "I found no AI agents on this Mac.".into();
    }
    let lines: Vec<String> = found
        .iter()
        .map(|a| {
            let note = match (a.cost, a.headless) {
                (agents::Cost::Local, _) => ", runs on this Mac",
                (_, false) => ", you use it in its own window",
                _ => "",
            };
            format!("• {}{note}", a.name)
        })
        .collect();
    format!("AI on this Mac:\n{}", lines.join("\n"))
}

fn study_mode(flag: &Path, args: &Value, now: i64) -> Result<String, String> {
    let on = args["on"].as_bool().ok_or("Study mode on or off?")?;
    let minutes = match &args["minutes"] {
        Value::Null => None,
        given => Some(
            given
                .as_f64()
                .filter(|m| (1.0..=1440.0).contains(m))
                .ok_or("Study mode can last from 1 minute to 24 hours.")? as i64,
        ),
    };
    let saved = match (on, minutes) {
        (true, Some(minutes)) => study::set_until(flag, now + minutes * 60),
        _ => study::set(flag, on),
    };
    saved.map_err(|e| e.to_string())?;
    Ok(match (on, minutes) {
        (true, Some(minutes)) => format!("Study mode is on for {minutes} min."),
        (true, None) => "Study mode is on. Only approvals and failures will notify you.".into(),
        (false, _) => "Study mode is off.".into(),
    })
}

/// Only apps from your own `apps.txt`, with the commands you wrote there.
fn my_app(
    list: &[App],
    name: &str,
    action: &str,
    run: &dyn Fn(&App, Action) -> Result<String, String>,
    open: &dyn Fn(&str) -> Result<(), String>,
) -> Result<String, String> {
    if list.is_empty() {
        return Err("Your app list is empty. See docs/SERVER_SETUP.md for apps.txt.".into());
    }
    let action = match action {
        "open" => Action::Open,
        "start" => Action::Start,
        "stop" => Action::Stop,
        "restart" => Action::Restart,
        "status" => Action::Status,
        _ => return Err("Should I open, start, stop or restart it, or check it?".into()),
    };
    let Some(app) = apps::find(list, name) else {
        let names: Vec<&str> = list.iter().map(|a| a.name.as_str()).collect();
        return Err(format!("Which app? Your list has {}.", names.join(", ")));
    };
    let said = run(app, action)?;
    if action == Action::Open {
        open(&app.url)?;
        return Ok(format!("Opened {}.", app.name));
    }
    Ok(said)
}

/// Runs the action, but answers after `wait` even if it is still going. The
/// action itself carries on: stopping it halfway could leave the app broken.
fn in_time(app: App, action: Action, ctl: Ctl, wait: Duration) -> Result<String, String> {
    let name = app.name.clone();
    let (tell, heard) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tell.send(appctl::run(&ctl, &app, action));
    });
    heard.recv_timeout(wait).unwrap_or_else(|_| {
        Err(format!(
            "{name} is taking a while. Ask me for its status in a minute."
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;

    const NOW: i64 = 1_797_000_000;

    fn agent(id: &str) -> DetectedAgent {
        let spec = agents::spec(id).unwrap();
        DetectedAgent {
            id: spec.id,
            name: spec.name,
            binary: None,
            app: None,
            control: spec.control,
            headless: spec.control != agents::Control::AppOnly,
            cost: spec.cost,
            strengths: spec.strengths,
        }
    }

    fn task(id: i64, state: State, updated: i64, request: &str) -> Task {
        Task {
            id,
            request: request.into(),
            state,
            agent: None,
            created: updated,
            updated,
            result: None,
        }
    }

    #[test]
    fn open_tasks_come_before_finished_ones() {
        assert!(tasks_text(&[], NOW).starts_with("No tasks"));
        let text = tasks_text(
            &[
                task(1, State::Done, NOW - 2 * DAY, "long ago"),
                task(2, State::Done, NOW - 60, "fix the login"),
                task(3, State::WaitingForYou, NOW - 9 * DAY, "deploy\nthe site"),
                task(4, State::Failed, NOW - 30, &"é".repeat(80)),
            ],
            NOW,
        );
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "1 open, 1 done in the last day.");
        assert_eq!(lines[1], "• 3 waiting for you: deploy the site");
        assert!(lines[2].starts_with("• 4 failed: é") && lines[2].ends_with('…'));
        assert_eq!(lines[3..], ["• 2 done: fix the login"]);
    }

    #[test]
    fn usage_is_for_one_ai_or_all() {
        let found = [
            (agent("claude-code"), Limit::Unknown),
            (agent("ollama"), Limit::Unlimited),
        ];
        for name in ["claude", "Claude Code", "claude-code"] {
            let said = usage(name, &found).unwrap();
            assert!(said.starts_with("Claude Code: I cannot read") && said.lines().count() == 1);
        }
        for all in ["", "all"] {
            assert_eq!(usage(all, &found).unwrap().lines().count(), 2);
        }
        assert!(usage("gemini", &found).unwrap_err().contains("gemini"));
        let text = agents_text(&[agent("claude-code"), agent("ollama")]);
        assert!(text.contains("• Claude Code\n") && text.contains("Ollama, runs on this Mac"));
    }

    #[test]
    fn study_mode_checks_its_arguments() {
        let dir = std::env::temp_dir().join(format!("friday-skills-{}", std::process::id()));
        let flag = dir.join("study-mode");
        let set = |args: Value| study_mode(&flag, &args, limits::now());
        assert!(set(json!({"on": true})).unwrap().contains("is on."));
        assert!(study::is_on(&flag));
        let timed = set(json!({"on": true, "minutes": 45})).unwrap();
        assert_eq!(timed, "Study mode is on for 45 min.");
        assert!(study::is_on(&flag));
        assert_eq!(set(json!({"on": false})).unwrap(), "Study mode is off.");
        for bad in [
            json!({}),
            json!({"on": "yes"}),
            json!({"on": true, "minutes": 0}),
            json!({"on": true, "minutes": "soon"}),
        ] {
            assert!(set(bad).is_err());
            assert!(!study::is_on(&flag));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn my_app_runs_only_what_is_on_your_list() {
        let (list, _) = apps::parse(
            "expense-tracker | http://h:1 | up | down\ncoffee-site | http://h:2 | up | down",
        );
        let ran = RefCell::new(Vec::new());
        let opened = RefCell::new(Vec::new());
        let ask = |name: &str, action: &str| {
            my_app(
                &list,
                name,
                action,
                &|app, action| {
                    ran.borrow_mut().push((app.name.clone(), action));
                    Ok("done".into())
                },
                &|url| {
                    opened.borrow_mut().push(url.to_string());
                    Ok(())
                },
            )
        };
        assert_eq!(ask("my expense tracker", "restart").unwrap(), "done");
        assert_eq!(ask("coffee site", "open").unwrap(), "Opened coffee-site.");
        assert!(ask("blog", "stop").unwrap_err().contains("expense-tracker"));
        assert!(ask("coffee site", "delete").is_err());
        assert!(ask("coffee site", "").is_err());
        let expected = [
            ("expense-tracker".to_string(), Action::Restart),
            ("coffee-site".to_string(), Action::Open),
        ];
        assert_eq!(*ran.borrow(), expected);
        assert_eq!(*opened.borrow(), ["http://h:2"]);
        let nothing = my_app(&[], "x", "stop", &|_, _| Ok("ran".into()), &|_| Ok(()));
        assert!(nothing.unwrap_err().contains("empty"));
    }

    #[test]
    fn other_skills_are_left_alone() {
        for skill in ["steam_friends", "steam_launch", "web_search", "set_volume"] {
            assert_eq!(perform(skill, &json!({})), None);
        }
    }
}
