// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Fallback chain: run the router's choices in order. If an agent fails, times
//! out or hits its limit, the next one takes over in the same task folder, so
//! the work done so far is kept. A cancel stops the whole chain.

use crate::output::{self, RunResult};
use crate::runner::{self, LOG_FILE, Outcome, RunSpec};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// One agent to try: its catalog id (for output parsing) and its command.
#[derive(Debug, Clone)]
pub struct Attempt {
    pub agent_id: String,
    pub spec: RunSpec,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tried {
    pub agent_id: String,
    pub outcome: Option<Outcome>,
    /// Why Friday moved on (empty for the agent that finished the task).
    pub why: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChainResult {
    /// The agent that finished the task, if any did.
    pub finished_by: Option<String>,
    /// The last parsed result (the winner's, or the last failure's).
    pub result: RunResult,
    pub tried: Vec<Tried>,
    pub cancelled: bool,
}

/// Runs `attempts` in order in `work_dir` until one succeeds.
pub fn run_chain(
    attempts: &[Attempt],
    work_dir: &Path,
    timeout: Duration,
    cancel: &AtomicBool,
) -> ChainResult {
    let mut chain = ChainResult {
        finished_by: None,
        result: RunResult::default(),
        tried: Vec::new(),
        cancelled: false,
    };
    for attempt in attempts {
        // Every agent works in the same folder, so later ones see earlier work.
        let spec = RunSpec {
            work_dir: work_dir.to_path_buf(),
            ..attempt.spec.clone()
        };
        let log = work_dir.join(LOG_FILE);
        let start = std::fs::metadata(&log).map(|m| m.len()).unwrap_or(0);
        let outcome = match runner::run_with(&spec, timeout, cancel) {
            Ok(o) => o,
            Err(e) => {
                chain.tried.push(Tried {
                    agent_id: attempt.agent_id.clone(),
                    outcome: None,
                    why: format!("could not start: {e}"),
                });
                continue;
            }
        };
        let printed = read_from(&log, start);
        let result = output::parse(&attempt.agent_id, &printed, outcome.succeeded());
        let why = match outcome {
            Outcome::Cancelled => "cancelled".to_string(),
            Outcome::TimedOut => "timed out".to_string(),
            _ if result.limit_reached => "hit its usage limit".to_string(),
            _ if result.is_error => result
                .errors
                .first()
                .cloned()
                .unwrap_or_else(|| "failed".into()),
            _ => String::new(),
        };
        let done = why.is_empty();
        chain.tried.push(Tried {
            agent_id: attempt.agent_id.clone(),
            outcome: Some(outcome),
            why,
        });
        chain.result = result;
        if outcome == Outcome::Cancelled {
            chain.cancelled = true;
            break;
        }
        if done {
            chain.finished_by = Some(attempt.agent_id.clone());
            break;
        }
    }
    chain
}

/// The log text written after byte `start` (this attempt's output only).
fn read_from(log: &Path, start: u64) -> String {
    let bytes = std::fs::read(log).unwrap_or_default();
    let from = (start as usize).min(bytes.len());
    String::from_utf8_lossy(&bytes[from..]).into_owned()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("friday-chain-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn fake(root: &Path, id: &str, body: &str) -> Attempt {
        let path = root.join(format!("fake-{id}"));
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        Attempt {
            agent_id: id.to_string(),
            spec: RunSpec {
                program: path,
                args: vec![],
                work_dir: PathBuf::from("/ignored"),
            },
        }
    }

    fn run(attempts: &[Attempt], work: &Path) -> ChainResult {
        run_chain(
            attempts,
            work,
            Duration::from_secs(20),
            &AtomicBool::new(false),
        )
    }

    #[test]
    fn limit_hands_over_and_keeps_the_work() {
        let root = temp("limit");
        let work = root.join("task");
        let first = fake(
            &root,
            "gemini-cli",
            "echo half > draft.txt; echo 'Error: Quota exceeded for today'; exit 1",
        );
        let second = fake(
            &root,
            "qwen-code",
            "cat draft.txt; echo done >> draft.txt; echo finished",
        );
        let chain = run(&[first, second], &work);
        assert_eq!(chain.finished_by.as_deref(), Some("qwen-code"));
        assert_eq!(chain.tried.len(), 2);
        assert_eq!(chain.tried[0].why, "hit its usage limit");
        assert!(chain.result.text.contains("half"), "{:?}", chain.result);
        assert!(chain.result.text.ends_with("finished"));
        assert!(
            !chain.result.text.contains("Quota"),
            "only the winner's output"
        );
        assert_eq!(
            std::fs::read_to_string(work.join("draft.txt")).unwrap(),
            "half\ndone\n"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn first_success_stops_the_chain() {
        let root = temp("ok");
        let chain = run(
            &[
                fake(&root, "opencode", "echo ok"),
                fake(&root, "qwen-code", "echo should-not-run > ran.txt"),
            ],
            &root.join("task"),
        );
        assert_eq!(chain.finished_by.as_deref(), Some("opencode"));
        assert_eq!(chain.tried.len(), 1);
        assert!(!root.join("task/ran.txt").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn failure_and_unstartable_agents_fall_through() {
        let root = temp("fail");
        let missing = Attempt {
            agent_id: "codex".into(),
            spec: RunSpec {
                program: root.join("nope"),
                args: vec![],
                work_dir: root.clone(),
            },
        };
        let chain = run(
            &[
                missing,
                fake(&root, "opencode", "echo 'Error: crashed'; exit 2"),
                fake(&root, "ollama", "echo answer"),
            ],
            &root.join("task"),
        );
        assert_eq!(chain.finished_by.as_deref(), Some("ollama"));
        assert!(chain.tried[0].why.starts_with("could not start"));
        assert_eq!(chain.tried[1].why, "Error: crashed");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn all_fail_gives_no_winner() {
        let root = temp("none");
        let chain = run(
            &[
                fake(&root, "opencode", "exit 1"),
                fake(&root, "qwen-code", "exit 1"),
            ],
            &root.join("task"),
        );
        assert_eq!(chain.finished_by, None);
        assert_eq!(chain.tried.len(), 2);
        assert!(chain.result.is_error);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cancel_stops_without_fallback() {
        let root = temp("cancel");
        let cancel = AtomicBool::new(true);
        let chain = run_chain(
            &[
                fake(&root, "opencode", "sleep 5"),
                fake(&root, "qwen-code", "echo ran > ran.txt"),
            ],
            &root.join("task"),
            Duration::from_secs(20),
            &cancel,
        );
        assert!(chain.cancelled);
        assert_eq!(chain.finished_by, None);
        assert_eq!(chain.tried.len(), 1);
        assert!(!root.join("task/ran.txt").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
