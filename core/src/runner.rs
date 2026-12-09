// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Runs one headless agent for one task, in the task's own folder
//! (`~/Friday/tasks/<id>/`), with everything it prints going to `task.log`.

use crate::agents::{self, DetectedAgent};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::Duration;

/// The log every run appends to, inside the task folder.
pub const LOG_FILE: &str = "task.log";

/// `~/Friday/tasks/<id>/`.
pub fn task_dir(home: &Path, task_id: i64) -> PathBuf {
    home.join("Friday/tasks").join(task_id.to_string())
}

/// What to start, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub work_dir: PathBuf,
}

impl RunSpec {
    /// The headless command for a detected agent, or `None` if it has no CLI
    /// binary or cannot run headless (or needs a model that was not given).
    pub fn for_agent(
        agent: &DetectedAgent,
        prompt: &str,
        model: Option<&str>,
        work_dir: PathBuf,
    ) -> Option<RunSpec> {
        let spec = agents::spec(agent.id)?;
        let args = agents::headless_args(spec, prompt, model)?;
        Some(RunSpec {
            program: agent.binary.clone()?,
            args,
            work_dir,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The agent exited by itself; `None` code means it was killed by a signal.
    Exited { success: bool, code: Option<i32> },
}

impl Outcome {
    pub fn succeeded(self) -> bool {
        matches!(self, Outcome::Exited { success: true, .. })
    }
}

/// Starts the agent in `spec.work_dir` (created if missing) and waits for it.
/// Its stdout and stderr stream straight into `task.log` as it runs.
pub fn run(spec: &RunSpec) -> std::io::Result<Outcome> {
    std::fs::create_dir_all(&spec.work_dir)?;
    let log_path = spec.work_dir.join(LOG_FILE);
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)?;
    writeln!(
        log,
        "== friday: starting {} ({} args)",
        spec.program.display(),
        spec.args.len()
    )?;
    let mut child = Command::new(&spec.program)
        .args(&spec.args)
        .current_dir(&spec.work_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log.try_clone()?))
        .stderr(Stdio::from(log.try_clone()?))
        .spawn()?;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    finish(&mut log, status)
}

fn finish(log: &mut File, status: ExitStatus) -> std::io::Result<Outcome> {
    writeln!(log, "== friday: exited with {status}")?;
    Ok(Outcome::Exited {
        success: status.success(),
        code: status.code(),
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("friday-runner-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A fake agent: a shell script that behaves like `claude -p <prompt>`.
    fn fake_agent(dir: &Path, body: &str) -> PathBuf {
        let path = dir.join("fake-agent");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn detected(id: &str) -> DetectedAgent {
        let spec = agents::spec(id).unwrap();
        DetectedAgent {
            id: spec.id,
            name: spec.name,
            binary: Some(PathBuf::from("/bin/true")),
            app: None,
            control: spec.control,
            headless: spec.control != agents::Control::AppOnly,
            cost: spec.cost,
            strengths: spec.strengths,
        }
    }

    fn log(spec: &RunSpec) -> String {
        std::fs::read_to_string(spec.work_dir.join(LOG_FILE)).unwrap()
    }

    #[test]
    fn task_dir_layout() {
        assert_eq!(
            task_dir(Path::new("/home/me"), 7),
            PathBuf::from("/home/me/Friday/tasks/7")
        );
    }

    #[test]
    fn fake_agent_end_to_end() {
        let root = temp("e2e");
        let program = fake_agent(
            &root,
            r#"echo "prompt: $2"; echo "cwd: $(pwd)"; echo oops >&2; echo made > result.txt"#,
        );
        let detected = DetectedAgent {
            binary: Some(program),
            ..detected("claude-code")
        };
        let work_dir = task_dir(&root, 1);
        let spec = RunSpec::for_agent(&detected, "say hi", None, work_dir.clone()).unwrap();
        assert_eq!(spec.args[0], "-p");
        let outcome = run(&spec).unwrap();
        assert!(outcome.succeeded());
        let text = log(&spec);
        assert!(text.contains("prompt: say hi"), "{text}");
        assert!(
            text.contains(&format!("cwd: {}", work_dir.display())),
            "{text}"
        );
        assert!(text.contains("oops"));
        assert!(text.contains("exited with"));
        assert_eq!(
            std::fs::read_to_string(work_dir.join("result.txt")).unwrap(),
            "made\n"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn failure_is_reported_and_log_appends() {
        let root = temp("fail");
        let spec = RunSpec {
            program: fake_agent(&root, "echo bad; exit 3"),
            args: vec![],
            work_dir: root.join("w"),
        };
        assert_eq!(
            run(&spec).unwrap(),
            Outcome::Exited {
                success: false,
                code: Some(3)
            }
        );
        run(&spec).unwrap();
        assert_eq!(log(&spec).matches("bad").count(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_program_is_an_error() {
        let root = temp("missing");
        let spec = RunSpec {
            program: root.join("nope"),
            args: vec![],
            work_dir: root.join("w"),
        };
        assert!(run(&spec).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn app_only_agent_has_no_command() {
        assert!(
            RunSpec::for_agent(&detected("antigravity"), "x", None, PathBuf::from("/tmp"))
                .is_none()
        );
    }
}
