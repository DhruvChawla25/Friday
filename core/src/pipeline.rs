// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! `fridayd run "<request>"`: request → classify → route → run (with
//! fallback) → result, printing the agent's output live as it arrives.

use crate::fallback::{self, Attempt, ChainResult};
use crate::router::{self, Candidate, Request, TaskType};
use crate::runner::{self, LOG_FILE, RunSpec};
use crate::tasks::{State, Store};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// A first, keyword-based guess at the task type and privacy. The Friday
/// brain (T30) replaces this with the local model; this stays as the offline
/// fallback.
pub fn classify(request: &str) -> Request {
    let text = format!(" {} ", request.to_lowercase());
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    let private = crate::privacy::is_private(request);
    let task = if has(&[
        "website",
        " site ",
        "landing page",
        " web page",
        "portfolio site",
    ]) {
        TaskType::Website
    } else if has(&[
        "research",
        "compare",
        "find out",
        "summarise",
        "summarize",
        "look up",
        "sources",
    ]) {
        TaskType::Research
    } else if has(&[
        " fix",
        " bug",
        " code",
        "refactor",
        "implement",
        " build",
        " app",
        "function",
        " test",
        " script",
        " api",
        "compile",
        "deploy",
    ]) {
        TaskType::Coding
    } else if has(&[
        " open ",
        " install ",
        "turn on",
        "turn off",
        "volume",
        "settings",
        "shutdown",
        " launch ",
    ]) {
        TaskType::SystemAction
    } else {
        TaskType::QuickQuestion
    };
    Request { task, private }
}

/// The result of one `fridayd run`.
#[derive(Debug)]
pub struct RunReport {
    pub task_id: i64,
    pub request: Request,
    /// The router's reason for its first choice, or why nothing could run.
    pub plan: String,
    pub chain: Option<ChainResult>,
    pub state: State,
}

/// Where and how a run happens.
#[derive(Debug, Clone)]
pub struct RunConfig {
    /// Task folders go in `<tasks_root>/Friday/tasks/<id>/` (normally `$HOME`).
    pub tasks_root: PathBuf,
    pub timeout: Duration,
    /// Vault values to mask in everything shown or stored.
    pub secrets: Vec<String>,
    /// Where the audit log goes; `None` turns it off (tests).
    pub audit_dir: Option<PathBuf>,
    /// Project memory sent along with the request (see `memory`); usually empty.
    /// The task, its routing and the audit log keep only the request itself.
    pub notes: String,
}

/// Runs a request end to end. `print` receives every line to show the user,
/// as it happens (the plan, the agent's live output, the outcome).
pub fn run(
    store: &Store,
    request_text: &str,
    candidates: &[Candidate],
    config: &RunConfig,
    now: impl Fn() -> i64,
    print: &mut dyn FnMut(&str),
) -> Result<RunReport, String> {
    let task = store.add(request_text, now()).map_err(|e| e.to_string())?;
    run_existing(store, task, candidates, config, now, print)
}

/// Creates the task folder. A fresh task never inherits another task's
/// output: a leftover log (from a reset or a second database reusing the
/// number) is moved aside, not lost. The server calls this before it
/// confirms a start, so a client never reads the old log.
pub fn prepare_task_dir(
    tasks_root: &std::path::Path,
    id: i64,
    now: i64,
) -> Result<PathBuf, String> {
    let work_dir = runner::task_dir(tasks_root, id);
    std::fs::create_dir_all(&work_dir).map_err(|e| e.to_string())?;
    let log_path = work_dir.join(LOG_FILE);
    if log_path.exists() {
        let old = work_dir.join(format!("{LOG_FILE}.{now}.old"));
        std::fs::rename(&log_path, &old).map_err(|e| e.to_string())?;
    }
    Ok(work_dir)
}

/// Runs a task that is already in the store (queued), e.g. one a client sent
/// to the server with `POST /tasks` and then started.
pub fn run_existing(
    store: &Store,
    task: crate::tasks::Task,
    candidates: &[Candidate],
    config: &RunConfig,
    now: impl Fn() -> i64,
    print: &mut dyn FnMut(&str),
) -> Result<RunReport, String> {
    if task.state != State::Queued {
        return Err(format!(
            "task {} is {}, not queued",
            task.id,
            task.state.as_str()
        ));
    }
    let request_text = task.request.as_str();
    let prompt = if config.notes.is_empty() {
        request_text.to_string()
    } else {
        format!("{request_text}\n\n{}", config.notes.trim_end())
    };
    // Everything shown or stored goes through redaction first.
    let secrets = &config.secrets;
    let mut print = |line: &str| print(&crate::redact::redact(line, secrets));
    let print: &mut dyn FnMut(&str) = &mut print;
    let audit = config
        .audit_dir
        .clone()
        .map(|d| crate::audit::AuditLog::new(d, config.secrets.clone()));
    let note = |actor: &str, action: &str, detail: &str| {
        if let Some(log) = &audit {
            let _ = log.record(crate::audit::Entry {
                ts: now(),
                task_id: Some(task.id),
                actor: actor.into(),
                action: action.into(),
                detail: detail.into(),
            });
        }
    };
    note("you", "task_added", request_text);
    let request = classify(request_text);
    store
        .transition(task.id, State::Planning, None, now())
        .map_err(|e| e.to_string())?;
    let mut ranked = router::route(request, candidates);
    // You named the AI when you queued it ("ask Claude ... in the background").
    if let Some(wanted) = &task.agent {
        ranked.retain(|choice| choice.agent_id == wanted);
    }
    let attempts: Vec<Attempt> = ranked
        .iter()
        .filter_map(|choice| {
            let c = candidates.iter().find(|c| c.agent.id == choice.agent_id)?;
            let spec = RunSpec::for_agent(&c.agent, &prompt, None, PathBuf::new())?;
            Some(Attempt {
                agent_id: choice.agent_id.to_string(),
                spec,
            })
        })
        .collect();
    let Some(first) = ranked.first() else {
        let why = if request.private {
            "No local AI is installed, and this task is private. Install Ollama to run it."
        } else if task.agent.is_some() {
            "The AI you asked for cannot take this now. Run `fridayd status` to see why."
        } else {
            "No AI that Friday can run is installed. Run `fridayd status` to see why."
        };
        print(why);
        note("friday", "failed", why);
        store
            .transition(task.id, State::Failed, Some(why), now())
            .map_err(|e| e.to_string())?;
        return Ok(RunReport {
            task_id: task.id,
            request,
            plan: why.into(),
            chain: None,
            state: State::Failed,
        });
    };
    let plan = format!("Task {}: using {}", task.id, first.reason);
    print(&plan);
    note("friday", "routed", &first.reason);
    store
        .set_agent(task.id, first.agent_id, now())
        .and_then(|_| store.transition(task.id, State::Running, None, now()))
        .map_err(|e| e.to_string())?;

    let work_dir = prepare_task_dir(&config.tasks_root, task.id, now())?;
    let cancel = AtomicBool::new(false);
    // Mark where this run's output starts *before* the agent starts, so a fast
    // agent's first lines are never skipped.
    let mut tail = LogTail::new(work_dir.join(LOG_FILE));
    let chain = std::thread::scope(|s| {
        let worker = s.spawn(|| fallback::run_chain(&attempts, &work_dir, config.timeout, &cancel));
        while !worker.is_finished() {
            tail.poll(print);
            std::thread::sleep(Duration::from_millis(100));
        }
        tail.poll(print);
        tail.flush(print);
        worker.join().expect("chain thread")
    });

    store
        .transition(task.id, State::Checking, None, now())
        .map_err(|e| e.to_string())?;
    // Paid usage counts toward the monthly budget (spending guard).
    if let Some(last) = chain.tried.last() {
        crate::spending::Ledger::new(store)
            .and_then(|l| l.record(Some(task.id), &last.agent_id, chain.result.cost_usd, now()))
            .map_err(|e| e.to_string())?;
    }
    let (state, summary) = match &chain.finished_by {
        Some(agent) => {
            if let Some(last) = chain.tried.iter().rev().nth(1) {
                print(&format!(
                    "({} {}, so {agent} took over)",
                    last.agent_id, last.why
                ));
            }
            store
                .set_agent(task.id, agent, now())
                .map_err(|e| e.to_string())?;
            (State::Done, chain.result.text.clone())
        }
        None => {
            let why: Vec<String> = chain
                .tried
                .iter()
                .map(|t| format!("{} {}", t.agent_id, t.why))
                .collect();
            (
                State::Failed,
                format!("Every AI failed: {}", why.join("; ")),
            )
        }
    };
    let summary = crate::redact::redact(&summary, secrets);
    for t in &chain.tried {
        let detail = if t.why.is_empty() { "finished" } else { &t.why };
        note(&t.agent_id, "agent_ran", detail);
    }
    note("friday", state.as_str(), &summary);
    store
        .transition(task.id, state, Some(&summary), now())
        .map_err(|e| e.to_string())?;
    print(&format!("Task {} {}.", task.id, state.as_str()));
    Ok(RunReport {
        task_id: task.id,
        request,
        plan,
        chain: Some(chain),
        state,
    })
}

/// Follows `task.log` and hands out complete new lines.
struct LogTail {
    path: PathBuf,
    offset: usize,
    partial: String,
}

impl LogTail {
    fn new(path: PathBuf) -> Self {
        let offset = std::fs::metadata(&path)
            .map(|m| m.len() as usize)
            .unwrap_or(0);
        LogTail {
            path,
            offset,
            partial: String::new(),
        }
    }

    fn poll(&mut self, print: &mut dyn FnMut(&str)) {
        let Ok(bytes) = std::fs::read(&self.path) else {
            return;
        };
        if bytes.len() <= self.offset {
            return;
        }
        self.partial
            .push_str(&String::from_utf8_lossy(&bytes[self.offset..]));
        self.offset = bytes.len();
        while let Some(end) = self.partial.find('\n') {
            let line: String = self.partial.drain(..=end).collect();
            if let Some(text) = crate::output::live_text(line.trim_end_matches(['\n', '\r'])) {
                print(&text);
            }
        }
    }

    fn flush(&mut self, print: &mut dyn FnMut(&str)) {
        if !self.partial.is_empty() {
            let line = std::mem::take(&mut self.partial);
            if let Some(text) = crate::output::live_text(&line) {
                print(&text);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{self, DetectedAgent};
    use crate::limits::Limit;

    #[test]
    fn classify_examples() {
        use TaskType::*;
        let cases = [
            ("build me a website for a coffee shop", Website, false),
            ("fix the login bug in my app", Coding, false),
            (
                "research the best laptops under 1 lakh and compare them",
                Research,
                false,
            ),
            ("what is the capital of Japan?", QuickQuestion, false),
            ("open Spotify", SystemAction, false),
            ("summarise my private diary notes", Research, true),
            (
                "write a script that renames my bank statements",
                Coding,
                true,
            ),
            ("best bank in India to work for", QuickQuestion, false),
            ("summarise my blood test report", Research, true),
            // How the app queues work the model called private.
            ("Private: sort the pictures from Goa", QuickQuestion, true),
        ];
        for (text, task, private) in cases {
            assert_eq!(classify(text), Request { task, private }, "{text}");
        }
    }

    #[cfg(unix)]
    mod e2e {
        use super::*;
        use std::os::unix::fs::PermissionsExt;
        use std::path::Path;

        fn temp(tag: &str) -> PathBuf {
            let dir =
                std::env::temp_dir().join(format!("friday-pipeline-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            dir
        }

        fn fake(root: &Path, id: &str, body: &str, limit: Limit) -> Candidate {
            let path = root.join(format!("fake-{id}"));
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            let spec = agents::spec(id).unwrap();
            Candidate {
                agent: DetectedAgent {
                    id: spec.id,
                    name: spec.name,
                    binary: Some(path),
                    app: None,
                    control: spec.control,
                    headless: true,
                    cost: spec.cost,
                    strengths: spec.strengths,
                },
                limit,
            }
        }

        fn run_it(
            store: &Store,
            text: &str,
            cands: &[Candidate],
            root: &Path,
        ) -> (RunReport, Vec<String>) {
            let mut lines = Vec::new();
            let report = run(
                store,
                text,
                cands,
                &RunConfig {
                    tasks_root: root.join("home"),
                    timeout: Duration::from_secs(20),
                    secrets: vec!["hunter2-secret".to_string()],
                    audit_dir: Some(root.join("audit")),
                    notes: String::new(),
                },
                || 100,
                &mut |l| lines.push(l.to_string()),
            )
            .unwrap();
            (report, lines)
        }

        #[test]
        fn request_to_result_with_a_fake_agent() {
            let root = temp("ok");
            let store = Store::in_memory().unwrap();
            let opencode = fake(
                &root,
                "opencode",
                r#"echo "working on: $2"; echo "<h1>Coffee</h1>" > index.html; echo "Site ready""#,
                Limit::Unknown,
            );
            let (report, lines) = run_it(
                &store,
                "build me a website for a coffee shop",
                &[opencode],
                &root,
            );
            assert_eq!(report.state, State::Done);
            assert!(lines[0].starts_with("Task 1: using OpenCode: good at websites"));
            assert!(lines.contains(&"working on: build me a website for a coffee shop".into()));
            assert_eq!(lines.last().unwrap(), "Task 1 done.");
            let task = store.get(1).unwrap();
            assert_eq!(task.state, State::Done);
            assert_eq!(task.agent.as_deref(), Some("opencode"));
            assert!(task.result.unwrap().ends_with("Site ready"));
            assert!(root.join("home/Friday/tasks/1/index.html").exists());
            let audit = crate::audit::AuditLog::new(root.join("audit"), vec![]).read_all();
            let actions: Vec<&str> = audit.iter().map(|e| e.action.as_str()).collect();
            assert_eq!(actions, vec!["task_added", "routed", "agent_ran", "done"]);
            let _ = std::fs::remove_dir_all(&root);
        }

        #[test]
        fn project_notes_reach_the_agent_but_not_the_task() {
            let root = temp("notes");
            let store = Store::in_memory().unwrap();
            let a = fake(&root, "opencode", r#"echo "got: $2""#, Limit::Unknown);
            let config = RunConfig {
                tasks_root: root.join("home"),
                timeout: Duration::from_secs(20),
                secrets: vec![],
                audit_dir: None,
                notes: "## Project notes\n- my bank app uses Swift\n".into(),
            };
            let mut lines = Vec::new();
            let report = run(&store, "fix my code", &[a], &config, || 100, &mut |l| {
                lines.push(l.to_string())
            })
            .unwrap();
            assert_eq!(report.state, State::Done);
            assert!(!report.request.private, "notes must not change the routing");
            assert!(lines.iter().any(|l| l.contains("bank app uses Swift")));
            assert_eq!(store.get(1).unwrap().request, "fix my code");
            let _ = std::fs::remove_dir_all(&root);
        }

        #[test]
        fn falls_back_and_says_so() {
            let root = temp("fallback");
            let store = Store::in_memory().unwrap();
            let gemini = fake(
                &root,
                "gemini-cli",
                "echo 'Error: Quota exceeded'; exit 1",
                Limit::Unknown,
            );
            let qwen = fake(&root, "qwen-code", "echo fixed", Limit::Unknown);
            let (report, lines) = run_it(&store, "fix the bug in my code", &[gemini, qwen], &root);
            assert_eq!(report.state, State::Done);
            assert!(
                lines.iter().any(|l| l.contains("qwen-code took over")),
                "{lines:?}"
            );
            assert_eq!(store.get(1).unwrap().agent.as_deref(), Some("qwen-code"));
            let _ = std::fs::remove_dir_all(&root);
        }

        #[test]
        fn output_and_result_are_redacted() {
            let root = temp("redact");
            let store = Store::in_memory().unwrap();
            let a = fake(
                &root,
                "opencode",
                "echo 'key ghp_0123456789abcdefABCDEF0123456789abcd'; echo 'pass hunter2-secret'",
                Limit::Unknown,
            );
            let (_, lines) = run_it(&store, "fix my code", &[a], &root);
            let all = lines.join("\n");
            assert!(
                all.contains("key [secret]") && all.contains("pass [secret]"),
                "{all}"
            );
            assert!(!all.contains("hunter2-secret") && !all.contains("ghp_0123"));
            let result = store.get(1).unwrap().result.unwrap();
            assert!(!result.contains("hunter2-secret") && !result.contains("ghp_0123"));
            let _ = std::fs::remove_dir_all(&root);
        }

        #[test]
        fn a_new_task_does_not_inherit_an_old_log() {
            let root = temp("oldlog");
            let dir = root.join("home/Friday/tasks/1");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(LOG_FILE), "old answer\n").unwrap();
            let store = Store::in_memory().unwrap();
            let a = fake(&root, "opencode", "echo new answer", Limit::Unknown);
            let (_, lines) = run_it(&store, "fix my code", &[a], &root);
            assert!(!lines.iter().any(|l| l.contains("old answer")), "{lines:?}");
            assert!(
                !std::fs::read_to_string(dir.join(LOG_FILE))
                    .unwrap()
                    .contains("old answer")
            );
            let kept = std::fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .any(|e| e.file_name().to_string_lossy().ends_with(".old"));
            assert!(kept, "the old log is kept, not deleted");
            let _ = std::fs::remove_dir_all(&root);
        }

        #[test]
        fn private_task_without_local_ai_fails_clearly() {
            let root = temp("private");
            let store = Store::in_memory().unwrap();
            let claude = fake(&root, "opencode", "echo should-not-run", Limit::Unknown);
            let (report, lines) = run_it(&store, "sort my private bank files", &[claude], &root);
            assert_eq!(report.state, State::Failed);
            assert!(lines[0].contains("Install Ollama"));
            assert_eq!(store.get(1).unwrap().state, State::Failed);
            let _ = std::fs::remove_dir_all(&root);
        }

        #[test]
        fn a_task_for_a_named_ai_goes_to_no_other() {
            let root = temp("named");
            let store = Store::in_memory().unwrap();
            let config = RunConfig {
                tasks_root: root.join("home"),
                timeout: Duration::from_secs(20),
                secrets: vec![],
                audit_dir: None,
                notes: String::new(),
            };
            // OpenCode fits websites as well and costs nothing, but was not asked for.
            let opencode = fake(&root, "opencode", "echo from-opencode", Limit::Unknown);
            let claude = fake(&root, "claude-code", "echo from-claude", Limit::Unknown);
            let go = |cands: &[Candidate]| {
                let task = store.add("build a website", 1).unwrap();
                let task = store.set_agent(task.id, "claude-code", 1).unwrap();
                run_existing(&store, task, cands, &config, || 100, &mut |_| {}).unwrap()
            };
            let report = go(&[opencode.clone(), claude]);
            assert!(report.plan.contains("Claude Code"), "{}", report.plan);
            let report = go(&[opencode]);
            assert_eq!(report.state, State::Failed);
            assert!(report.plan.contains("you asked for"), "{}", report.plan);
            let _ = std::fs::remove_dir_all(&root);
        }

        #[test]
        fn all_failing_marks_the_task_failed() {
            let root = temp("allfail");
            let store = Store::in_memory().unwrap();
            let a = fake(
                &root,
                "opencode",
                "echo 'Error: boom'; exit 1",
                Limit::Unknown,
            );
            let (report, _) = run_it(&store, "fix my code", &[a], &root);
            assert_eq!(report.state, State::Failed);
            assert!(
                store
                    .get(1)
                    .unwrap()
                    .result
                    .unwrap()
                    .contains("Every AI failed")
            );
            let _ = std::fs::remove_dir_all(&root);
        }
    }
}
