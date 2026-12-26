// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! The daily summary: what finished, what failed, what waits for you, and how
//! much limit is left. Sent once a day (and holds what study mode kept back).

use crate::limits::Limit;
use crate::tasks::{State, Task};

/// One AI's limit, for the last line of the summary.
pub struct LimitLine<'a> {
    pub name: &'a str,
    pub limit: &'a Limit,
}

/// Builds the summary for tasks updated in `[since, now]`. Waiting tasks are
/// always listed, however old.
pub fn build(tasks: &[Task], limits: &[LimitLine<'_>], since: i64, now: i64) -> String {
    let recent = |t: &&Task| t.updated >= since && t.updated <= now;
    let count = |s: State| tasks.iter().filter(recent).filter(|t| t.state == s).count();
    let waiting: Vec<&Task> = tasks
        .iter()
        .filter(|t| t.state == State::WaitingForYou)
        .collect();
    let running = tasks
        .iter()
        .filter(|t| matches!(t.state, State::Running | State::Planning | State::Checking))
        .count();
    let queued = tasks.iter().filter(|t| t.state == State::Queued).count();

    let mut out = format!("Friday daily summary ({})\n", crate::audit::date(now));
    out.push_str(&format!(
        "Done {} · Failed {} · Waiting for you {} · Running {} · Queued {}\n",
        count(State::Done),
        count(State::Failed),
        waiting.len(),
        running,
        queued
    ));
    let line = |t: &Task| format!("  task {}: {}\n", t.id, short(&t.request, 60));
    if !waiting.is_empty() {
        out.push_str("Waiting for you (fridayd approvals):\n");
        waiting.iter().for_each(|t| out.push_str(&line(t)));
    }
    let failed: Vec<&Task> = tasks
        .iter()
        .filter(recent)
        .filter(|t| t.state == State::Failed)
        .collect();
    if !failed.is_empty() {
        out.push_str("Failed:\n");
        for t in failed {
            out.push_str(line(t).trim_end());
            if let Some(why) = &t.result {
                out.push_str(&format!(" ({})", short(why, 60)));
            }
            out.push('\n');
        }
    }
    let done: Vec<&Task> = tasks
        .iter()
        .filter(recent)
        .filter(|t| t.state == State::Done)
        .collect();
    if !done.is_empty() {
        out.push_str("Done:\n");
        done.iter().for_each(|t| out.push_str(&line(t)));
    }
    if !limits.is_empty() {
        let parts: Vec<String> = limits
            .iter()
            .map(|l| format!("{} {}", l.name, crate::status::limit_text_at(l.limit, now)))
            .collect();
        out.push_str(&format!("Limits: {}\n", parts.join(" · ")));
    }
    if tasks.iter().filter(recent).count() == 0 && waiting.is_empty() {
        out.push_str("A quiet day: no tasks.\n");
    }
    out.push_str(&crate::habits::offers_text(tasks, now));
    out
}

fn short(text: &str, max: usize) -> String {
    let one_line = text.replace('\n', " ");
    if one_line.chars().count() <= max {
        one_line
    } else {
        one_line.chars().take(max - 1).collect::<String>() + "…"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::Window;

    const NOW: i64 = 1_796_990_000; // 11 Dec 2026, evening UTC
    const DAY: i64 = 86_400;

    fn task(id: i64, state: State, updated: i64, result: Option<&str>) -> Task {
        Task {
            id,
            request: format!("request {id}"),
            state,
            agent: None,
            created: updated,
            updated,
            result: result.map(String::from),
        }
    }

    #[test]
    fn full_summary_text() {
        let tasks = vec![
            task(1, State::Done, NOW - 100, Some("ok")),
            task(2, State::Done, NOW - 2 * DAY, None),
            task(3, State::Failed, NOW - 50, Some("every AI hit its limit")),
            task(4, State::WaitingForYou, NOW - 3 * DAY, None),
            task(5, State::Running, NOW - 10, None),
            task(6, State::Queued, NOW - 5, None),
        ];
        let claude = Limit::Known {
            five_hour: Some(Window {
                used_percent: 34.0,
                resets_at: None,
            }),
            seven_day: None,
            stale: false,
        };
        let limits = [
            LimitLine {
                name: "Claude Code",
                limit: &claude,
            },
            LimitLine {
                name: "Ollama",
                limit: &Limit::Unlimited,
            },
        ];
        let text = build(&tasks, &limits, NOW - DAY, NOW);
        assert_eq!(
            text,
            "Friday daily summary (2026-12-11)\n\
             Done 1 · Failed 1 · Waiting for you 1 · Running 1 · Queued 1\n\
             Waiting for you (fridayd approvals):\n  task 4: request 4\n\
             Failed:\n  task 3: request 3 (every AI hit its limit)\n\
             Done:\n  task 1: request 1\n\
             Limits: Claude Code 34% 5h · Ollama unlimited\n"
        );
    }

    #[test]
    fn repeated_requests_become_a_shortcut_offer() {
        let tasks: Vec<Task> = (1..=3)
            .map(|i| {
                let mut t = task(i, State::Done, NOW - i * 60, None);
                t.request = "Please fix the failing tests".into();
                t
            })
            .collect();
        let text = build(&tasks, &[], NOW - DAY, NOW);
        assert!(text.ends_with(
            "Shortcut idea: You asked \"Please fix the failing tests\" 3 times this month. Save it as the shortcut \"fix-failing-tests\"?\n"
        ), "{text}");
    }

    #[test]
    fn quiet_day() {
        let text = build(&[], &[], NOW - DAY, NOW);
        assert!(text.ends_with("A quiet day: no tasks.\n"));
        assert!(text.contains("Done 0 · Failed 0"));
    }

    #[test]
    fn long_requests_are_shortened() {
        let mut t = task(1, State::Done, NOW, None);
        t.request = "a".repeat(100);
        let text = build(&[t], &[], NOW - DAY, NOW);
        assert!(text.contains(&format!("{}…", "a".repeat(59))));
    }
}
