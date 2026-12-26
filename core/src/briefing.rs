// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! The morning briefing: what happened overnight, what waits for you, today's
//! revision from the study plan, and limits left. Calendar and unread counts
//! are added by the Mac app once it links to Core (T38).

use crate::planner::{self, Exam, Plan};
use crate::summary::LimitLine;
use crate::tasks::{State, Task};

/// "Overnight" means the last 14 hours (e.g. 6 pm to 8 am).
pub const OVERNIGHT_SECS: i64 = 14 * 3600;

pub fn build(tasks: &[Task], limits: &[LimitLine<'_>], exams: &[Exam], now: i64) -> String {
    let since = now - OVERNIGHT_SECS;
    let recent = |s: State| -> Vec<&Task> {
        tasks
            .iter()
            .filter(|t| t.state == s && t.updated >= since && t.updated <= now)
            .collect()
    };
    let done = recent(State::Done);
    let failed = recent(State::Failed);
    let waiting: Vec<&Task> = tasks
        .iter()
        .filter(|t| t.state == State::WaitingForYou)
        .collect();

    let mut out = format!(
        "Good morning. Friday briefing for {}.\n",
        crate::audit::date(now)
    );
    if done.is_empty() && failed.is_empty() {
        out.push_str("Overnight: nothing finished.\n");
    } else {
        out.push_str(&format!(
            "Overnight: {} done, {} failed.\n",
            done.len(),
            failed.len()
        ));
        for t in &failed {
            out.push_str(&format!("  failed: task {} {}\n", t.id, short(&t.request)));
        }
    }
    if !waiting.is_empty() {
        out.push_str(&format!(
            "Waiting for you: {} (fridayd approvals)\n",
            waiting.len()
        ));
        for t in &waiting {
            out.push_str(&format!("  task {} {}\n", t.id, short(&t.request)));
        }
    }
    let today = now.div_euclid(86_400);
    if let Some((_, items)) = planner::plan(exams, today).into_iter().next() {
        let text: Vec<String> = items
            .iter()
            .map(|p| match p {
                Plan::Exam(s) => format!("EXAM today: {s}. Good luck!"),
                Plan::Revise {
                    subject,
                    last_chance: true,
                } => format!("revise {subject} (exam tomorrow)"),
                Plan::Revise { subject, .. } => format!("revise {subject}"),
            })
            .collect();
        if !text.is_empty() {
            out.push_str(&format!("Study: {}\n", text.join(", ")));
        }
    }
    if !limits.is_empty() {
        let parts: Vec<String> = limits
            .iter()
            .map(|l| format!("{} {}", l.name, crate::status::limit_text_at(l.limit, now)))
            .collect();
        out.push_str(&format!("Limits: {}\n", parts.join(" · ")));
    }
    out.push_str(&crate::habits::offers_text(tasks, now));
    out
}

fn short(text: &str) -> String {
    let line = text.replace('\n', " ");
    if line.chars().count() <= 50 {
        line
    } else {
        line.chars().take(49).collect::<String>() + "…"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::Limit;

    fn task(id: i64, state: State, updated: i64, req: &str) -> Task {
        Task {
            id,
            request: req.into(),
            state,
            agent: None,
            created: updated,
            updated,
            result: None,
        }
    }

    #[test]
    fn full_briefing() {
        // 2026-12-15 08:00 UTC
        let now = planner::parse_date("2026-12-15").unwrap() * 86_400 + 8 * 3600;
        let tasks = vec![
            task(1, State::Done, now - 3600, "build the coffee site"),
            task(2, State::Failed, now - 7200, "deploy to vercel"),
            task(3, State::Done, now - 2 * 86_400, "old task"),
            task(4, State::WaitingForYou, now - 5 * 86_400, "install ffmpeg"),
        ];
        let (exams, _) = planner::parse("2026-12-16 Physics\n2026-12-19 Maths");
        let limits = [LimitLine {
            name: "Ollama",
            limit: &Limit::Unlimited,
        }];
        assert_eq!(
            build(&tasks, &limits, &exams, now),
            "Good morning. Friday briefing for 2026-12-15.\n\
             Overnight: 1 done, 1 failed.\n  failed: task 2 deploy to vercel\n\
             Waiting for you: 1 (fridayd approvals)\n  task 4 install ffmpeg\n\
             Study: revise Physics (exam tomorrow)\n\
             Limits: Ollama unlimited\n"
        );
    }

    #[test]
    fn briefing_offers_shortcuts() {
        let now = planner::parse_date("2026-12-15").unwrap() * 86_400 + 8 * 3600;
        let tasks: Vec<Task> = (1..=3)
            .map(|i| task(i, State::Done, now - i * 86_400, "check my limits"))
            .collect();
        assert!(
            build(&tasks, &[], &[], now)
                .contains("Shortcut idea: You asked \"check my limits\" 3 times")
        );
    }

    #[test]
    fn quiet_morning_and_exam_day() {
        let now = planner::parse_date("2026-12-19").unwrap() * 86_400 + 8 * 3600;
        let (exams, _) = planner::parse("2026-12-19 Maths");
        let text = build(&[], &[], &exams, now);
        assert_eq!(
            text,
            "Good morning. Friday briefing for 2026-12-19.\nOvernight: nothing finished.\nStudy: EXAM today: Maths. Good luck!\n"
        );
        assert!(!build(&[], &[], &[], now).contains("Study"));
    }
}
