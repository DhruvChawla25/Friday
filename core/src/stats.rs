// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! `fridayd stats`: how Friday did over a period: tasks done and failed, per
//! AI, the success rate, and money spent.

use crate::tasks::{State, Task};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    Week,
    Month,
    Year,
}

/// Unix seconds at the start of the week (Monday), month or year that
/// contains `now` (UTC).
pub fn period_start(period: Period, now: i64) -> i64 {
    let date = crate::audit::date(now);
    let y: i64 = date[..4].parse().unwrap_or(1970);
    let m: i64 = date[5..7].parse().unwrap_or(1);
    let today = now.div_euclid(86_400);
    let day = match period {
        // Day 0 (1 Jan 1970) was a Thursday, three days after a Monday.
        Period::Week => today - (today + 3).rem_euclid(7),
        Period::Month => crate::planner::days_from_civil(y, m, 1),
        Period::Year => crate::planner::days_from_civil(y, 1, 1),
    };
    day * 86_400
}

#[derive(Debug, Default, PartialEq)]
pub struct Stats {
    pub done: usize,
    pub failed: usize,
    pub cancelled: usize,
    /// agent → (done, failed)
    pub per_agent: BTreeMap<String, (usize, usize)>,
    pub spent_usd: f64,
}

/// Counts tasks that finished at or after `since`.
pub fn compute(tasks: &[Task], spent_usd: f64, since: i64) -> Stats {
    let mut s = Stats {
        spent_usd,
        ..Stats::default()
    };
    for t in tasks.iter().filter(|t| t.updated >= since) {
        let agent = t.agent.clone().unwrap_or_else(|| "none".into());
        match t.state {
            State::Done => {
                s.done += 1;
                s.per_agent.entry(agent).or_default().0 += 1;
            }
            State::Failed => {
                s.failed += 1;
                s.per_agent.entry(agent).or_default().1 += 1;
            }
            State::Cancelled => s.cancelled += 1,
            _ => {}
        }
    }
    s
}

pub fn render(s: &Stats, label: &str) -> String {
    let finished = s.done + s.failed;
    if finished + s.cancelled == 0 {
        return format!("No finished tasks {label}.\n");
    }
    // Only cancelled tasks: there is no success rate, and 0% would look like failures.
    let rate = (100 * s.done)
        .checked_div(finished)
        .map(|r| format!(" ({r}% succeeded)"))
        .unwrap_or_default();
    let mut out = format!(
        "Friday {label}: {} done, {} failed, {} cancelled{rate}\n",
        s.done, s.failed, s.cancelled
    );
    for (agent, (d, f)) in &s.per_agent {
        out.push_str(&format!("  {agent:<14} {d} done, {f} failed\n"));
    }
    out.push_str(&format!("  Spent: ${:.2}\n", s.spent_usd));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: i64, state: State, agent: Option<&str>, updated: i64) -> Task {
        Task {
            id,
            request: "x".into(),
            state,
            agent: agent.map(String::from),
            created: updated,
            updated,
            result: None,
        }
    }

    #[test]
    fn period_starts() {
        let now = crate::planner::parse_date("2026-12-31").unwrap() * 86_400 + 3600;
        assert_eq!(
            crate::audit::date(period_start(Period::Month, now)),
            "2026-12-01"
        );
        assert_eq!(
            crate::audit::date(period_start(Period::Year, now)),
            "2026-01-01"
        );
        assert_eq!(period_start(Period::Month, now) % 86_400, 0);
    }

    #[test]
    fn weeks_start_on_monday() {
        let start = |d: &str| {
            let noon = crate::planner::parse_date(d).unwrap() * 86_400 + 43_200;
            crate::audit::date(period_start(Period::Week, noon))
        };
        assert_eq!(start("2026-12-28"), "2026-12-28", "a Monday");
        assert_eq!(start("2027-01-01"), "2026-12-28", "across the new year");
        assert_eq!(start("2027-01-03"), "2026-12-28", "a Sunday");
        assert_eq!(start("2027-01-04"), "2027-01-04");
    }

    #[test]
    fn counts_and_text() {
        let since = 1_000;
        let tasks = vec![
            task(1, State::Done, Some("claude-code"), 2_000),
            task(2, State::Done, Some("claude-code"), 2_000),
            task(3, State::Failed, Some("gemini-cli"), 2_000),
            task(4, State::Done, Some("ollama"), 2_000),
            task(5, State::Cancelled, None, 2_000),
            task(6, State::Running, Some("opencode"), 2_000),
            task(7, State::Done, Some("claude-code"), 500),
        ];
        let s = compute(&tasks, 1.234, since);
        assert_eq!((s.done, s.failed, s.cancelled), (3, 1, 1));
        assert_eq!(s.per_agent["claude-code"], (2, 0));
        assert_eq!(
            render(&s, "this month"),
            "Friday this month: 3 done, 1 failed, 1 cancelled (75% succeeded)\n\
             \x20 claude-code    2 done, 0 failed\n\
             \x20 gemini-cli     0 done, 1 failed\n\
             \x20 ollama         1 done, 0 failed\n\
             \x20 Spent: $1.23\n"
        );
        let cancelled = [task(1, State::Cancelled, None, 2_000)];
        assert_eq!(
            render(&compute(&cancelled, 0.0, since), "this week"),
            "Friday this week: 0 done, 0 failed, 1 cancelled\n  Spent: $0.00\n"
        );
        assert_eq!(
            render(&compute(&[], 0.0, since), "this year"),
            "No finished tasks this year.\n"
        );
    }
}
