// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Usage-aware autopilot: big jobs on a paid plan wait for the limit to
//! reset when it is already above 80%, so your Claude limit is not burned
//! on one task. Small jobs and free or local agents always run now.

use crate::agents::Cost;
use crate::limits::Limit;
use crate::router::AVOID_ABOVE_PERCENT;

#[derive(Debug, Clone, PartialEq)]
pub enum Decision {
    RunNow,
    /// Start at this Unix time (when the busy window resets).
    WaitUntil(i64),
    /// Over the limit with no known reset time: give it to another agent.
    UseAnotherAgent,
}

/// A rough "big job" test: long requests, or words that mean a lot of work.
pub fn is_big(request: &str) -> bool {
    let lower = request.to_lowercase();
    request.chars().count() > 300
        || [
            "entire",
            "whole",
            "rewrite",
            "migrate",
            "refactor",
            "full website",
            "from scratch",
            "every file",
            "all files",
            "complete app",
        ]
        .iter()
        .any(|w| lower.contains(w))
}

/// When to start a job on an agent with this cost and limit.
pub fn decide(cost: Cost, limit: &Limit, big: bool) -> Decision {
    if cost != Cost::Plan || !big {
        return Decision::RunNow;
    }
    let Limit::Known {
        five_hour,
        seven_day,
        stale: false,
    } = limit
    else {
        // Unknown or old numbers: nothing to plan around.
        return Decision::RunNow;
    };
    let busy: Vec<_> = five_hour
        .iter()
        .chain(seven_day.iter())
        .filter(|w| w.used_percent > AVOID_ABOVE_PERCENT)
        .collect();
    if busy.is_empty() {
        return Decision::RunNow;
    }
    // Every busy window must have reset; wait for the latest of them.
    match busy
        .iter()
        .map(|w| w.resets_at)
        .collect::<Option<Vec<i64>>>()
    {
        Some(times) => Decision::WaitUntil(times.into_iter().max().expect("not empty")),
        None => Decision::UseAnotherAgent,
    }
}

/// One line for the user.
pub fn explain(decision: &Decision, agent: &str, now: i64) -> String {
    match decision {
        Decision::RunNow => format!("Starting now on {agent}."),
        Decision::WaitUntil(at) => {
            let mins = ((at - now).max(0) + 59) / 60;
            let wait = if mins >= 60 {
                format!("{}h {:02}m", mins / 60, mins % 60)
            } else {
                format!("{mins} min")
            };
            format!(
                "{agent} is above 80% of its limit; this big job starts when it resets in {wait}."
            )
        }
        Decision::UseAnotherAgent => {
            format!(
                "{agent} is above 80% of its limit and its reset time is unknown; using another AI."
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::Window;

    const NOW: i64 = 1_797_000_000;

    fn limit(five: (f64, Option<i64>), seven: (f64, Option<i64>), stale: bool) -> Limit {
        let w = |(used_percent, resets_at)| {
            Some(Window {
                used_percent,
                resets_at,
            })
        };
        Limit::Known {
            five_hour: w(five),
            seven_day: w(seven),
            stale,
        }
    }

    #[test]
    fn decision_table() {
        let busy5 = limit((90.0, Some(NOW + 3600)), (40.0, Some(NOW + 86_400)), false);
        let busy_both = limit((95.0, Some(NOW + 3600)), (85.0, Some(NOW + 86_400)), false);
        let fine = limit((50.0, Some(NOW + 3600)), (60.0, None), false);
        let no_reset = limit((90.0, None), (10.0, None), false);
        let stale = limit((99.0, Some(NOW + 60)), (99.0, None), true);
        let cases = [
            (Cost::Plan, &busy5, true, Decision::WaitUntil(NOW + 3600)),
            (
                Cost::Plan,
                &busy_both,
                true,
                Decision::WaitUntil(NOW + 86_400),
            ),
            (Cost::Plan, &busy5, false, Decision::RunNow),
            (Cost::Plan, &fine, true, Decision::RunNow),
            (Cost::Plan, &no_reset, true, Decision::UseAnotherAgent),
            (Cost::Plan, &stale, true, Decision::RunNow),
            (Cost::Plan, &Limit::Unknown, true, Decision::RunNow),
            (Cost::FreeTier, &busy5, true, Decision::RunNow),
            (Cost::Local, &Limit::Unlimited, true, Decision::RunNow),
        ];
        for (cost, l, big, expected) in cases {
            assert_eq!(decide(cost, l, big), expected, "{cost:?} {l:?} big={big}");
        }
    }

    #[test]
    fn big_jobs() {
        assert!(is_big("rewrite the whole backend in Rust"));
        assert!(is_big("build a full website for my bakery"));
        assert!(is_big(&"a".repeat(301)));
        assert!(!is_big("fix the typo in the README"));
    }

    #[test]
    fn explanations() {
        assert_eq!(
            explain(&Decision::RunNow, "Claude Code", NOW),
            "Starting now on Claude Code."
        );
        assert_eq!(
            explain(&Decision::WaitUntil(NOW + 5_400), "Claude Code", NOW),
            "Claude Code is above 80% of its limit; this big job starts when it resets in 1h 30m."
        );
        assert!(explain(&Decision::WaitUntil(NOW + 61), "X", NOW).ends_with("in 2 min."));
        assert!(explain(&Decision::UseAnotherAgent, "X", NOW).contains("using another AI"));
    }
}
