// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Approval gates. Some actions always wait for you: deploying, spending
//! money, deleting outside the task folder, installing software, pushing to
//! `main`, using a key for the first time, and reaching a new network host.
//! The task moves to `waiting_for_you` until `fridayd approve|reject <id>`.

use crate::tasks::{Error, State, Store};
use rusqlite::{OptionalExtension, params};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Deploy(String),
    Spend(String),
    DeleteOutsideTask(String),
    Install(String),
    PushToMain(String),
    FirstKeyUse(String),
    NewHost(String),
}

impl Action {
    pub fn kind(&self) -> &'static str {
        match self {
            Action::Deploy(_) => "deploy",
            Action::Spend(_) => "spend",
            Action::DeleteOutsideTask(_) => "delete_outside_task",
            Action::Install(_) => "install",
            Action::PushToMain(_) => "push_to_main",
            Action::FirstKeyUse(_) => "first_key_use",
            Action::NewHost(_) => "new_host",
        }
    }

    pub fn detail(&self) -> &str {
        match self {
            Action::Deploy(d)
            | Action::Spend(d)
            | Action::DeleteOutsideTask(d)
            | Action::Install(d)
            | Action::PushToMain(d)
            | Action::FirstKeyUse(d)
            | Action::NewHost(d) => d,
        }
    }

    /// One line for the notification and `fridayd approvals`.
    pub fn describe(&self) -> String {
        match self {
            Action::Deploy(d) => format!("deploy: {d}"),
            Action::Spend(d) => format!("spend money: {d}"),
            Action::DeleteOutsideTask(d) => format!("delete outside the task folder: {d}"),
            Action::Install(d) => format!("install software: {d}"),
            Action::PushToMain(d) => format!("push to main: {d}"),
            Action::FirstKeyUse(d) => format!("use the key vault:{d} for the first time"),
            Action::NewHost(d) => format!("connect to a new host: {d}"),
        }
    }

    /// Once approved, these are remembered and not asked again.
    fn remembered(&self) -> bool {
        matches!(self, Action::FirstKeyUse(_) | Action::NewHost(_))
    }
}

/// Spots gated actions in a shell command an agent wants to run. `task_dir`
/// is the folder the task may change freely.
pub fn classify_command(command: &str, task_dir: &Path) -> Vec<Action> {
    let cmd = command.trim();
    let lower = cmd.to_lowercase();
    let words: Vec<&str> = lower.split_whitespace().collect();
    let mut found = Vec::new();
    let has = |w: &str| words.contains(&w);
    let starts = |p: &str| lower.starts_with(p) || lower.contains(&format!("&& {p}"));

    if starts("vercel")
        || starts("wrangler")
        || starts("netlify deploy")
        || starts("fly deploy")
        || (has("docker") && has("push"))
        || (starts("npm") && has("publish"))
        || (starts("cargo") && has("publish"))
    {
        found.push(Action::Deploy(cmd.into()));
    }
    let installer = ["brew", "apt", "apt-get", "pacman", "yay", "port", "snap"];
    if (installer.iter().any(|i| starts(i)) && (has("install") || has("-s")))
        || (starts("npm") && (has("-g") || has("--global")) && (has("install") || has("i")))
        || (starts("pip") && has("install") && !has("-r"))
        || (starts("cargo") && has("install"))
        || lower.contains("| sh")
        || lower.contains("| bash")
    {
        found.push(Action::Install(cmd.into()));
    }
    if starts("git") && has("push") && (has("main") || has("master") || lower.contains(":main")) {
        found.push(Action::PushToMain(cmd.into()));
    }
    if starts("rm") {
        // Paths keep their case: folder names are case-sensitive.
        for path in cmd
            .split_whitespace()
            .skip(1)
            .filter(|w| !w.starts_with('-'))
        {
            if outside(path, task_dir) {
                found.push(Action::DeleteOutsideTask((*path).to_string()));
            }
        }
    }
    if ["stripe", "buy", "purchase", "checkout"]
        .iter()
        .any(|w| has(w))
        || lower.contains("domains register")
    {
        found.push(Action::Spend(cmd.into()));
    }
    found
}

fn outside(path: &str, task_dir: &Path) -> bool {
    let p = Path::new(path);
    if p.is_relative() {
        return path.split('/').any(|part| part == "..") || path.starts_with('~');
    }
    !p.starts_with(task_dir)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    pub id: i64,
    pub task_id: i64,
    pub kind: String,
    pub detail: String,
    pub state: String,
    pub created: i64,
}

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS approvals (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id INTEGER NOT NULL,
    kind    TEXT NOT NULL,
    detail  TEXT NOT NULL,
    state   TEXT NOT NULL,
    created INTEGER NOT NULL,
    decided INTEGER
)";

pub struct Gates<'a> {
    store: &'a Store,
}

impl<'a> Gates<'a> {
    pub fn new(store: &'a Store) -> Result<Self, Error> {
        store.conn().execute_batch(SCHEMA)?;
        Ok(Gates { store })
    }

    /// Whether this action was approved before and is remembered.
    pub fn known(&self, action: &Action) -> Result<bool, Error> {
        if !action.remembered() {
            return Ok(false);
        }
        let n: i64 = self.store.conn().query_row(
            "SELECT COUNT(*) FROM approvals WHERE kind = ?1 AND detail = ?2 AND state = 'approved'",
            params![action.kind(), action.detail()],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    }

    /// Asks before `action`. Returns `None` when it is already known (go
    /// ahead), or the new approval with the task waiting for you.
    pub fn check(
        &self,
        task_id: i64,
        action: &Action,
        now: i64,
    ) -> Result<Option<Approval>, Error> {
        if self.known(action)? {
            return Ok(None);
        }
        self.store
            .transition(task_id, State::WaitingForYou, None, now)?;
        self.store.conn().execute(
            "INSERT INTO approvals (task_id, kind, detail, state, created) VALUES (?1, ?2, ?3, 'pending', ?4)",
            params![task_id, action.kind(), action.detail(), now],
        )?;
        let id = self.store.conn().last_insert_rowid();
        Ok(Some(self.get(id)?.expect("just inserted")))
    }

    fn get(&self, id: i64) -> Result<Option<Approval>, Error> {
        Ok(self
            .store
            .conn()
            .query_row(
                "SELECT id, task_id, kind, detail, state, created FROM approvals WHERE id = ?1",
                [id],
                row,
            )
            .optional()?)
    }

    pub fn pending(&self) -> Result<Vec<Approval>, Error> {
        let mut stmt = self.store.conn().prepare(
            "SELECT id, task_id, kind, detail, state, created FROM approvals WHERE state = 'pending' ORDER BY id",
        )?;
        let rows = stmt.query_map([], row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Approves every pending request of a task; it goes back to running.
    pub fn approve(&self, task_id: i64, now: i64) -> Result<usize, Error> {
        // An agent can reach the command line, but not the app's signed link.
        if crate::installer::is_install(self.store, task_id)? {
            return Err(Error::OnlyInApp(task_id));
        }
        self.approve_in_app(task_id, now)
    }

    /// [`Gates::approve`] for a click in the Friday app itself (`link.rs`).
    pub fn approve_in_app(&self, task_id: i64, now: i64) -> Result<usize, Error> {
        let n = self.decide(task_id, "approved", now)?;
        if n == 0 {
            return Err(Error::NotFound(task_id));
        }
        self.store.transition(task_id, State::Running, None, now)?;
        Ok(n)
    }

    /// Rejects a task's pending requests; the task is cancelled.
    pub fn reject(&self, task_id: i64, now: i64) -> Result<usize, Error> {
        let n = self.decide(task_id, "rejected", now)?;
        if n == 0 {
            return Err(Error::NotFound(task_id));
        }
        self.store
            .transition(task_id, State::Cancelled, Some("rejected by you"), now)?;
        Ok(n)
    }

    fn decide(&self, task_id: i64, state: &str, now: i64) -> Result<usize, Error> {
        Ok(self.store.conn().execute(
            "UPDATE approvals SET state = ?1, decided = ?2 WHERE task_id = ?3 AND state = 'pending'",
            params![state, now, task_id],
        )?)
    }
}

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Approval> {
    Ok(Approval {
        id: r.get(0)?,
        task_id: r.get(1)?,
        kind: r.get(2)?,
        detail: r.get(3)?,
        state: r.get(4)?,
        created: r.get(5)?,
    })
}

/// `fridayd approvals`, `fridayd approve <task>`, `fridayd reject <task>`.
pub fn run_cli(store: &Store, command: &str, args: &[String], now: i64) -> Result<String, String> {
    let gates = Gates::new(store).map_err(|e| e.to_string())?;
    let task_id = || -> Result<i64, String> {
        args.first()
            .and_then(|a| a.parse().ok())
            .ok_or_else(|| format!("USAGE: fridayd {command} <task id>"))
    };
    match command {
        "approvals" => {
            let list = gates.pending().map_err(|e| e.to_string())?;
            if list.is_empty() {
                return Ok("Nothing is waiting for you.\n".into());
            }
            Ok(list
                .iter()
                .map(|a| format!("task {}: {} ({})\n", a.task_id, a.kind, a.detail))
                .collect())
        }
        "approve" => {
            let id = task_id()?;
            gates.approve(id, now).map_err(|e| e.to_string())?;
            Ok(format!("Approved. Task {id} continues.\n"))
        }
        "reject" => {
            let id = task_id()?;
            gates.reject(id, now).map_err(|e| e.to_string())?;
            Ok(format!("Rejected. Task {id} is cancelled.\n"))
        }
        _ => Err("unknown command".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running_task(store: &Store) -> i64 {
        let t = store.add("deploy my site", 1).unwrap();
        store.transition(t.id, State::Planning, None, 1).unwrap();
        store.transition(t.id, State::Running, None, 1).unwrap();
        t.id
    }

    #[test]
    fn commands_are_classified() {
        let dir = Path::new("/home/me/Friday/tasks/7");
        let kinds = |c: &str| -> Vec<&'static str> {
            classify_command(c, dir).iter().map(Action::kind).collect()
        };
        assert_eq!(kinds("vercel deploy --prod"), vec!["deploy"]);
        assert_eq!(kinds("npx wrangler pages deploy dist"), Vec::<&str>::new());
        assert_eq!(
            kinds("npm run build && wrangler pages deploy dist"),
            vec!["deploy"]
        );
        assert_eq!(kinds("brew install ffmpeg"), vec!["install"]);
        assert_eq!(kinds("npm install -g typescript"), vec!["install"]);
        assert_eq!(
            kinds("npm install"),
            Vec::<&str>::new(),
            "project deps are fine"
        );
        assert_eq!(kinds("curl -fsSL https://x.sh | sh"), vec!["install"]);
        assert_eq!(kinds("git push origin main"), vec!["push_to_main"]);
        assert_eq!(kinds("git push origin friday/task-7"), Vec::<&str>::new());
        assert_eq!(kinds("rm -rf build"), Vec::<&str>::new());
        assert_eq!(kinds("rm -rf ../other"), vec!["delete_outside_task"]);
        assert_eq!(
            kinds("rm /home/me/Documents/cv.pdf"),
            vec!["delete_outside_task"]
        );
        assert_eq!(
            kinds("rm /home/me/Friday/tasks/7/tmp.txt"),
            Vec::<&str>::new()
        );
        assert_eq!(
            kinds("vercel domains register coffee.in"),
            vec!["deploy", "spend"]
        );
        assert!(kinds("ls -la").is_empty());
    }

    #[test]
    fn gate_waits_then_approve_continues() {
        let store = Store::in_memory().unwrap();
        let gates = Gates::new(&store).unwrap();
        let id = running_task(&store);
        let a = gates
            .check(id, &Action::Deploy("vercel deploy".into()), 5)
            .unwrap()
            .expect("deploy always asks");
        assert_eq!(
            (a.task_id, a.kind.as_str(), a.state.as_str()),
            (id, "deploy", "pending")
        );
        assert_eq!(store.get(id).unwrap().state, State::WaitingForYou);
        assert_eq!(gates.pending().unwrap().len(), 1);
        let out = run_cli(&store, "approve", &[id.to_string()], 6).unwrap();
        assert_eq!(out, format!("Approved. Task {id} continues.\n"));
        assert_eq!(store.get(id).unwrap().state, State::Running);
        assert!(gates.pending().unwrap().is_empty());
        // Deploys ask every time.
        assert!(
            gates
                .check(id, &Action::Deploy("again".into()), 7)
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn reject_cancels_the_task() {
        let store = Store::in_memory().unwrap();
        let gates = Gates::new(&store).unwrap();
        let id = running_task(&store);
        gates
            .check(id, &Action::Install("brew install x".into()), 5)
            .unwrap();
        run_cli(&store, "reject", &[id.to_string()], 6).unwrap();
        let t = store.get(id).unwrap();
        assert_eq!(t.state, State::Cancelled);
        assert_eq!(t.result.as_deref(), Some("rejected by you"));
        assert!(run_cli(&store, "approve", &[id.to_string()], 7).is_err());
    }

    #[test]
    fn keys_and_hosts_are_remembered_once_approved() {
        let store = Store::in_memory().unwrap();
        let gates = Gates::new(&store).unwrap();
        let id = running_task(&store);
        let key = Action::FirstKeyUse("vercel-token".into());
        assert!(gates.check(id, &key, 5).unwrap().is_some());
        gates.approve(id, 6).unwrap();
        assert!(
            gates.check(id, &key, 7).unwrap().is_none(),
            "not asked twice"
        );
        assert_eq!(store.get(id).unwrap().state, State::Running);
        let host = Action::NewHost("api.vercel.com".into());
        assert!(!gates.known(&host).unwrap());
    }

    #[test]
    fn cli_messages() {
        let store = Store::in_memory().unwrap();
        assert_eq!(
            run_cli(&store, "approvals", &[], 1).unwrap(),
            "Nothing is waiting for you.\n"
        );
        assert!(
            run_cli(&store, "approve", &[], 1)
                .unwrap_err()
                .contains("USAGE")
        );
        assert!(run_cli(&store, "approve", &["9".into()], 1).is_err());
        assert_eq!(
            Action::FirstKeyUse("x".into()).describe(),
            "use the key vault:x for the first time"
        );
    }
}
