// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! The parallel queue: up to [`MAX_PARALLEL`] tasks run at once. Tasks that
//! work on a git repository each get their own worktree and branch, so two
//! agents never edit the same checkout.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Default number of tasks that may run at the same time.
pub const MAX_PARALLEL: usize = 3;

/// The branch a task's worktree is on.
pub fn branch_name(task_id: i64) -> String {
    format!("friday/task-{task_id}")
}

/// Where a task works. With `repo`, a new git worktree of it on its own
/// branch at `<task_dir>/work`; without, `task_dir` itself.
pub fn prepare_workspace(
    task_id: i64,
    task_dir: &Path,
    repo: Option<&Path>,
) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(task_dir)?;
    let Some(repo) = repo else {
        return Ok(task_dir.to_path_buf());
    };
    let work = task_dir.join("work");
    if work.join(".git").exists() {
        return Ok(work); // already prepared (e.g. after a fallback)
    }
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["worktree", "add", "-b", &branch_name(task_id)])
        .arg(&work)
        .output()?;
    if !out.status.success() {
        return Err(std::io::Error::other(format!(
            "git worktree add failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(work)
}

/// Removes a task's worktree (its branch stays, so the work can be reviewed).
pub fn remove_workspace(repo: &Path, work: &Path) -> std::io::Result<()> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["worktree", "remove", "--force"])
        .arg(work)
        .output()?;
    if out.status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ))
    }
}

/// Runs `job` on every item with at most `max` at once and returns the
/// results in the same order as `items`.
pub fn run_all<T, R, F>(items: Vec<T>, max: usize, job: F) -> Vec<R>
where
    T: Send,
    R: Send,
    F: Fn(T) -> R + Sync,
{
    let max = max.max(1);
    let total = items.len();
    let queue = Mutex::new(items.into_iter().enumerate());
    let results: Mutex<Vec<Option<R>>> = Mutex::new((0..total).map(|_| None).collect());
    std::thread::scope(|s| {
        for _ in 0..max.min(total) {
            s.spawn(|| {
                loop {
                    let next = queue.lock().expect("queue lock").next();
                    let Some((i, item)) = next else { break };
                    let r = job(item);
                    results.lock().expect("results lock")[i] = Some(r);
                }
            });
        }
    });
    results
        .into_inner()
        .expect("results lock")
        .into_iter()
        .map(|r| r.expect("every job ran"))
        .collect()
}

/// Counts how many jobs run at once (used by tests and the status view).
#[derive(Default)]
pub struct Load {
    now: AtomicUsize,
    peak: AtomicUsize,
}

impl Load {
    /// Marks one job as running until the guard is dropped.
    pub fn enter(&self) -> LoadGuard<'_> {
        let n = self.now.fetch_add(1, Ordering::SeqCst) + 1;
        self.peak.fetch_max(n, Ordering::SeqCst);
        LoadGuard(self)
    }
    pub fn running(&self) -> usize {
        self.now.load(Ordering::SeqCst)
    }
    pub fn peak(&self) -> usize {
        self.peak.load(Ordering::SeqCst)
    }
}

pub struct LoadGuard<'a>(&'a Load);

impl Drop for LoadGuard<'_> {
    fn drop(&mut self) {
        self.0.now.fetch_sub(1, Ordering::SeqCst);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::runner::{self, RunSpec};
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("friday-queue-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn git(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn repo(root: &Path) -> PathBuf {
        let repo = root.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        std::fs::write(repo.join("README.md"), "hello\n").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-q", "-m", "init"]);
        repo
    }

    #[test]
    fn run_all_keeps_order_and_limits_parallelism() {
        let load = Load::default();
        let out = run_all((0..7).collect(), 3, |i: u64| {
            let _g = load.enter();
            std::thread::sleep(Duration::from_millis(60));
            i * 10
        });
        assert_eq!(out, vec![0, 10, 20, 30, 40, 50, 60]);
        assert_eq!(load.peak(), 3);
        assert_eq!(load.running(), 0);
        assert!(run_all(Vec::<u8>::new(), 3, |x| x).is_empty());
    }

    #[test]
    fn three_tasks_on_one_repo_run_at_once_without_clashing() {
        let root = temp("worktrees");
        let repo = repo(&root);
        let agent = root.join("fake-agent");
        // Each fake agent edits the same file name in its own checkout.
        std::fs::write(
            &agent,
            "#!/bin/sh\nsleep 1\necho \"$1\" > notes.txt\ngit add notes.txt\n\
             git -c user.name=T -c user.email=t@example.com commit -q -m \"task $1\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&agent, std::fs::Permissions::from_mode(0o755)).unwrap();

        let load = Load::default();
        let start = Instant::now();
        let results = run_all(vec![1i64, 2, 3], MAX_PARALLEL, |id| {
            // Count the whole job, so the check is about the queue, not git's speed.
            let _g = load.enter();
            let work = prepare_workspace(id, &root.join(format!("tasks/{id}")), Some(&repo))?;
            runner::run(&RunSpec {
                program: agent.clone(),
                args: vec![id.to_string()],
                work_dir: work.clone(),
            })
            .map(|o| (work, o))
        });
        assert_eq!(load.peak(), 3, "all three ran at the same time");
        assert!(
            start.elapsed() < Duration::from_millis(2800),
            "ran in parallel, not one after another"
        );
        for (id, r) in (1..=3).zip(results) {
            let (work, outcome) = r.unwrap();
            assert!(outcome.succeeded());
            assert_eq!(
                std::fs::read_to_string(work.join("notes.txt")).unwrap(),
                format!("{id}\n")
            );
            let log = git(&repo, &["log", "--format=%s", &branch_name(id)]);
            assert!(log.starts_with(&format!("task {id}\n")), "{log}");
            remove_workspace(&repo, &work).unwrap();
        }
        // The main checkout was never touched.
        assert!(!repo.join("notes.txt").exists());
        assert_eq!(git(&repo, &["log", "--format=%s", "main"]), "init\n");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn no_repo_means_plain_task_folder_and_prepare_is_repeatable() {
        let root = temp("plain");
        let dir = root.join("tasks/9");
        assert_eq!(prepare_workspace(9, &dir, None).unwrap(), dir);
        let repo = repo(&root);
        let first = prepare_workspace(4, &root.join("tasks/4"), Some(&repo)).unwrap();
        let again = prepare_workspace(4, &root.join("tasks/4"), Some(&repo)).unwrap();
        assert_eq!(first, again);
        assert!(prepare_workspace(5, &root.join("tasks/5"), Some(&root.join("nope"))).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
