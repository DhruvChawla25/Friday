// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Router v1: which AI gets a task. A pure function over what is installed
//! and how much limit each AI has left, so every decision can be tested.
//! See "Routing" in `docs/FRIDAY_AI_DESIGN.md`.

use crate::agents::{self, Cost, DetectedAgent};
use crate::limits::Limit;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TaskType {
    Coding,
    Website,
    Research,
    QuickQuestion,
    SystemAction,
}

impl TaskType {
    /// The catalog strength that fits this task type.
    fn strength(self) -> Option<&'static str> {
        match self {
            TaskType::Coding => Some("coding"),
            TaskType::Website => Some("website"),
            TaskType::Research => Some("research"),
            TaskType::QuickQuestion => Some("quick-question"),
            TaskType::SystemAction => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            TaskType::Coding => "coding",
            TaskType::Website => "websites",
            TaskType::Research => "research",
            TaskType::QuickQuestion => "quick questions",
            TaskType::SystemAction => "system actions",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request {
    pub task: TaskType,
    /// The task touches private data: only local models may see it.
    pub private: bool,
}

/// One installed agent and its current limit.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub agent: DetectedAgent,
    pub limit: Limit,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Choice {
    pub agent_id: &'static str,
    pub score: i32,
    /// One line for the user, e.g. "Claude Code: best for coding; 34% of its limit used".
    pub reason: String,
}

/// Above this share of a limit, an agent is only a last resort.
pub const AVOID_ABOVE_PERCENT: f64 = 80.0;

const FIT: i32 = 30;
const AVOID_PENALTY: i32 = 100;

/// How good an agent is in general (higher is better).
fn quality(id: &str) -> i32 {
    match id {
        "claude-code" => 20,
        "codex" => 15,
        "gemini-cli" => 12,
        "opencode" => 10,
        "ollama" | "lm-studio" => 5,
        _ => 8,
    }
}

fn cost_penalty(cost: Cost) -> i32 {
    match cost {
        // The user's paid plan is protected by default.
        Cost::Plan => 5,
        Cost::FreeTier | Cost::Local => 0,
    }
}

/// Ranks the candidates, best first. Agents that cannot run headless, whose
/// flags are unverified, that may not see private data, or whose limit is used
/// up are left out. Agents above [`AVOID_ABOVE_PERCENT`] rank after all others.
pub fn route(request: Request, candidates: &[Candidate]) -> Vec<Choice> {
    let mut choices: Vec<Choice> = candidates
        .iter()
        .filter(|c| allowed(request, c))
        .map(|c| score(request, c))
        .collect();
    // Stable sort keeps catalog order for ties.
    choices.sort_by_key(|c| std::cmp::Reverse(c.score));
    choices
}

fn allowed(request: Request, c: &Candidate) -> bool {
    let verified = agents::spec(c.agent.id).is_some_and(|s| s.flags_verified);
    let local = c.agent.cost == Cost::Local;
    let used_up = c.limit.pressure().is_some_and(|p| p >= 100.0);
    c.agent.headless && verified && (local || !request.private) && !used_up
}

fn score(request: Request, c: &Candidate) -> Choice {
    let fits = request
        .task
        .strength()
        .is_some_and(|s| c.agent.strengths.contains(&s));
    let mut score = quality(c.agent.id) - cost_penalty(c.agent.cost);
    if fits {
        score += FIT;
    }
    let limit_note = match (&c.limit, c.limit.pressure()) {
        (Limit::Unlimited, _) => "no limit".to_string(),
        (_, Some(p)) if p > AVOID_ABOVE_PERCENT => {
            score -= AVOID_PENALTY;
            format!("{p:.0}% of its limit used, last resort")
        }
        (_, Some(p)) => {
            score -= (p / 10.0) as i32;
            format!("{p:.0}% of its limit used")
        }
        // Unknown or stale numbers: a small penalty for the uncertainty.
        (_, None) => {
            score -= 2;
            "limit unknown".to_string()
        }
    };
    let fit_note = if fits {
        format!("good at {}", request.task.label())
    } else {
        format!("not a specialist in {}", request.task.label())
    };
    let private_note = if request.private {
        "; private, stays on this Mac"
    } else {
        ""
    };
    Choice {
        agent_id: c.agent.id,
        score,
        reason: format!("{}: {fit_note}; {limit_note}{private_note}", c.agent.name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::Window;
    use std::path::PathBuf;

    fn agent(id: &str) -> DetectedAgent {
        let spec = agents::spec(id).unwrap();
        DetectedAgent {
            id: spec.id,
            name: spec.name,
            binary: Some(PathBuf::from("/bin/x")),
            app: None,
            control: spec.control,
            headless: spec.control != agents::Control::AppOnly,
            cost: spec.cost,
            strengths: spec.strengths,
        }
    }

    fn used(percent: f64) -> Limit {
        Limit::Known {
            five_hour: Some(Window {
                used_percent: percent,
                resets_at: None,
            }),
            seven_day: None,
            stale: false,
        }
    }

    fn c(id: &str, limit: Limit) -> Candidate {
        Candidate {
            agent: agent(id),
            limit,
        }
    }

    fn ids(choices: &[Choice]) -> Vec<&str> {
        choices.iter().map(|c| c.agent_id).collect()
    }

    fn all(claude: Limit) -> Vec<Candidate> {
        vec![
            c("claude-code", claude),
            c("opencode", Limit::Unknown),
            c("qwen-code", Limit::Unknown),
            c("gemini-cli", Limit::Unknown),
            c("ollama", Limit::Unlimited),
        ]
    }

    fn req(task: TaskType, private: bool) -> Request {
        Request { task, private }
    }

    #[test]
    fn routing_table() {
        use TaskType::*;
        // (request, Claude's usage, expected first choice, expected last choice)
        let cases = [
            (req(Coding, false), used(34.0), "claude-code", "ollama"),
            (req(Website, false), used(10.0), "claude-code", "ollama"),
            (req(Research, false), used(10.0), "gemini-cli", "ollama"),
            (req(QuickQuestion, false), used(10.0), "ollama", "qwen-code"),
            (req(Coding, false), used(85.0), "gemini-cli", "claude-code"),
            (
                req(Research, false),
                used(95.0),
                "gemini-cli",
                "claude-code",
            ),
            (
                req(SystemAction, false),
                used(10.0),
                "claude-code",
                "ollama",
            ),
        ];
        for (request, limit, first, last) in cases {
            let ranked = route(request, &all(limit.clone()));
            let order = ids(&ranked);
            assert_eq!(
                order.first(),
                Some(&first),
                "{request:?} {limit:?}: {order:?}"
            );
            assert_eq!(
                order.last(),
                Some(&last),
                "{request:?} {limit:?}: {order:?}"
            );
        }
    }

    #[test]
    fn private_goes_local_only() {
        let ranked = route(req(TaskType::Coding, true), &all(used(0.0)));
        assert_eq!(ids(&ranked), vec!["ollama"]);
        assert!(ranked[0].reason.contains("stays on this Mac"));
        let none = route(req(TaskType::Coding, true), &[c("claude-code", used(0.0))]);
        assert!(none.is_empty());
    }

    #[test]
    fn used_up_unverified_and_app_only_are_left_out() {
        let candidates = vec![
            c("claude-code", used(100.0)),
            c("cursor-agent", Limit::Unknown),
            c("antigravity", Limit::Unknown),
            c("codex", Limit::Unknown),
        ];
        let flags = |id| agents::spec(id).unwrap().flags_verified;
        let expected: Vec<&str> = ["codex"].into_iter().filter(|id| flags(id)).collect();
        assert!(!flags("cursor-agent"));
        assert_eq!(
            ids(&route(req(TaskType::Coding, false), &candidates)),
            expected
        );
    }

    #[test]
    fn stale_or_unknown_limit_is_a_small_penalty_not_exclusion() {
        let stale = Limit::Known {
            five_hour: Some(Window {
                used_percent: 99.0,
                resets_at: None,
            }),
            seven_day: None,
            stale: true,
        };
        let ranked = route(req(TaskType::Coding, false), &[c("claude-code", stale)]);
        assert_eq!(ranked.len(), 1);
        assert!(ranked[0].reason.contains("limit unknown"));
    }

    #[test]
    fn reason_is_one_readable_line() {
        let ranked = route(req(TaskType::Coding, false), &all(used(34.0)));
        assert_eq!(
            ranked[0].reason,
            "Claude Code: good at coding; 34% of its limit used"
        );
        assert!(ranked.iter().all(|c| !c.reason.contains('\n')));
        let last = route(req(TaskType::Coding, false), &all(used(90.0)));
        assert!(last.last().unwrap().reason.ends_with("last resort"));
    }

    #[test]
    fn nothing_installed_means_no_choice() {
        assert!(route(req(TaskType::Coding, false), &[]).is_empty());
    }
}
