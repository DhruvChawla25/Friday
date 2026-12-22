// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Runs one headless agent for one task, in the task's own folder
//! (`~/Friday/tasks/<id>/`), with everything it prints going to `task.log`.

use crate::agents::{self, DetectedAgent};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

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
    /// Ran longer than the timeout; Friday killed it and everything it started.
    TimedOut,
    /// Cancelled by the user; Friday killed it and everything it started.
    Cancelled,
}

/// Default time limit for one run: 30 minutes.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30 * 60);

impl Outcome {
    pub fn succeeded(self) -> bool {
        matches!(self, Outcome::Exited { success: true, .. })
    }
}

/// [`run_with`] using [`DEFAULT_TIMEOUT`] and no cancel switch.
pub fn run(spec: &RunSpec) -> std::io::Result<Outcome> {
    run_with(spec, DEFAULT_TIMEOUT, &AtomicBool::new(false))
}

/// Starts the agent in `spec.work_dir` (created if missing) and waits for it.
/// Its stdout and stderr stream straight into `task.log` as it runs. When
/// `timeout` passes or `cancel` becomes true, the agent's whole process group
/// (the agent plus anything it started) is killed.
pub fn run_with(
    spec: &RunSpec,
    timeout: Duration,
    cancel: &AtomicBool,
) -> std::io::Result<Outcome> {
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
    let mut command = Command::new(&spec.program);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its own process group, so cancel can kill the whole tree.
        command.process_group(0);
    }
    command
        .args(&spec.args)
        .current_dir(&spec.work_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log.try_clone()?))
        .stderr(Stdio::from(log.try_clone()?));
    let mut child = spawn(&mut command)?;
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        let stop = if cancel.load(Ordering::SeqCst) {
            Some(Outcome::Cancelled)
        } else if start.elapsed() >= timeout {
            Some(Outcome::TimedOut)
        } else {
            None
        };
        if let Some(outcome) = stop {
            kill_tree(&mut child);
            let _ = child.wait();
            writeln!(log, "== friday: {outcome:?}, stopped the agent")?;
            return Ok(outcome);
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    finish(&mut log, status)
}

/// Spawns, retrying briefly while the program file is still open for writing
/// elsewhere ("text file busy"), e.g. right after an agent updated itself.
fn spawn(command: &mut Command) -> std::io::Result<Child> {
    let mut tries = 0;
    loop {
        match command.spawn() {
            #[cfg(unix)]
            Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) && tries < 20 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(25));
            }
            other => return other,
        }
    }
}

#[cfg(unix)]
fn kill_tree(child: &mut Child) {
    // The child leads its own process group (see `process_group(0)`), so a
    // negative pid signals the agent and every process it started.
    if let Ok(pid) = i32::try_from(child.id()) {
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
    let _ = child.kill();
}

#[cfg(not(unix))]
fn kill_tree(child: &mut Child) {
    let _ = child.kill();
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
            // macOS temp folders are symlinks (/var -> /private/var); `pwd` may print either.
            text.contains(&format!("cwd: {}", work_dir.display()))
                || text.contains(&format!(
                    "cwd: {}",
                    work_dir.canonicalize().unwrap().display()
                )),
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

    /// True while a process with this pid exists.
    fn alive(pid: i32) -> bool {
        unsafe { libc::kill(pid, 0) == 0 }
    }

    /// A fake agent that starts a sleeping child, records its pid, then sleeps.
    fn sleeper(root: &Path) -> RunSpec {
        RunSpec {
            program: fake_agent(root, "sleep 30 & echo $! > child.pid; sleep 30"),
            args: vec![],
            work_dir: root.join("w"),
        }
    }

    fn child_pid(spec: &RunSpec) -> i32 {
        std::fs::read_to_string(spec.work_dir.join("child.pid"))
            .unwrap()
            .trim()
            .parse()
            .unwrap()
    }

    fn wait_gone(pid: i32) -> bool {
        (0..200).any(|_| {
            std::thread::sleep(Duration::from_millis(50));
            !alive(pid)
        })
    }

    /// Waits until the fake agent has started its child, so there is a tree to kill.
    fn wait_for_child(work_dir: &Path) {
        let file = work_dir.join("child.pid");
        // The newline comes last, so the whole pid is there.
        let written = || std::fs::read_to_string(&file).is_ok_and(|t| t.ends_with('\n'));
        for _ in 0..600 {
            if written() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("the fake agent did not start within 30 s");
    }

    #[test]
    fn timeout_kills_the_whole_tree() {
        let root = temp("timeout");
        // On a busy Mac the agent can need longer than the timeout to start
        // its child, so try again with more time until there was a tree.
        let mut timeout = Duration::from_millis(500);
        let spec = loop {
            let _ = std::fs::remove_dir_all(root.join("w"));
            let spec = sleeper(&root);
            let start = Instant::now();
            let outcome = run_with(&spec, timeout, &AtomicBool::new(false)).unwrap();
            assert_eq!(outcome, Outcome::TimedOut);
            assert!(start.elapsed() < timeout + Duration::from_secs(10));
            let pid = std::fs::read_to_string(spec.work_dir.join("child.pid"));
            if pid.is_ok_and(|t| t.ends_with('\n')) {
                break spec;
            }
            timeout *= 2;
            assert!(timeout < Duration::from_secs(30), "the agent never started");
        };
        assert!(wait_gone(child_pid(&spec)), "grandchild survived");
        assert!(log(&spec).contains("TimedOut"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cancel_kills_the_whole_tree() {
        let root = temp("cancel");
        let spec = sleeper(&root);
        let cancel = AtomicBool::new(false);
        let outcome = std::thread::scope(|s| {
            s.spawn(|| {
                wait_for_child(&spec.work_dir);
                cancel.store(true, Ordering::SeqCst);
            });
            run_with(&spec, DEFAULT_TIMEOUT, &cancel).unwrap()
        });
        assert_eq!(outcome, Outcome::Cancelled);
        assert!(wait_gone(child_pid(&spec)), "grandchild survived");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn default_timeout_is_thirty_minutes() {
        assert_eq!(DEFAULT_TIMEOUT, Duration::from_secs(1800));
    }

    #[test]
    fn app_only_agent_has_no_command() {
        assert!(
            RunSpec::for_agent(&detected("antigravity"), "x", None, PathBuf::from("/tmp"))
                .is_none()
        );
    }
}
