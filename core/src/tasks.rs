// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Tasks and their SQLite store. Every request becomes a task that moves
//! through `queued → planning → waiting_for_you → running → checking →
//! done | failed | cancelled`. Illegal moves are rejected, so a finished task
//! can never start again by accident.

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Queued,
    Planning,
    WaitingForYou,
    Running,
    Checking,
    Done,
    Failed,
    Cancelled,
}

impl State {
    pub const ALL: [State; 8] = [
        State::Queued,
        State::Planning,
        State::WaitingForYou,
        State::Running,
        State::Checking,
        State::Done,
        State::Failed,
        State::Cancelled,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            State::Queued => "queued",
            State::Planning => "planning",
            State::WaitingForYou => "waiting_for_you",
            State::Running => "running",
            State::Checking => "checking",
            State::Done => "done",
            State::Failed => "failed",
            State::Cancelled => "cancelled",
        }
    }

    pub fn parse(text: &str) -> Option<State> {
        State::ALL.into_iter().find(|s| s.as_str() == text)
    }

    /// Done, failed and cancelled tasks never move again.
    pub fn is_final(self) -> bool {
        matches!(self, State::Done | State::Failed | State::Cancelled)
    }

    /// Whether a task may move from `self` to `next`.
    pub fn can_move_to(self, next: State) -> bool {
        use State::*;
        if self.is_final() {
            return false;
        }
        if next == Cancelled {
            return true;
        }
        matches!(
            (self, next),
            (Queued, Planning)
                | (Planning, WaitingForYou | Running | Failed)
                | (WaitingForYou, Running | Planning)
                // An approval gate can pause a running task (T24).
                | (Running, Checking | WaitingForYou | Failed)
                // Checking can send the work back for another try.
                | (Checking, Done | Failed | Running)
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Task {
    pub id: i64,
    pub request: String,
    pub state: State,
    /// Catalog id of the agent doing the work, once chosen.
    pub agent: Option<String>,
    /// Unix seconds.
    pub created: i64,
    pub updated: i64,
    pub result: Option<String>,
}

#[derive(Debug)]
pub enum Error {
    NotFound(i64),
    IllegalMove {
        id: i64,
        from: State,
        to: State,
    },
    EmptyRequest,
    /// Installing an app is approved in the Friday app and nowhere else.
    OnlyInApp(i64),
    Db(rusqlite::Error),
    Io(std::io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotFound(id) => write!(f, "no task {id}"),
            Error::IllegalMove { id, from, to } => write!(
                f,
                "task {id} cannot go from {} to {}",
                from.as_str(),
                to.as_str()
            ),
            Error::EmptyRequest => write!(f, "the request is empty"),
            Error::OnlyInApp(id) => write!(
                f,
                "task {id} installs an app, so approve it in the Friday app's dashboard"
            ),
            Error::Db(e) => write!(f, "database: {e}"),
            Error::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Db(e)
    }
}

/// `~/Library/Application Support/Friday/core.db` on macOS,
/// `$XDG_DATA_HOME/friday/core.db` (default `~/.local/share/friday/`) elsewhere.
pub fn default_db_path() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    if cfg!(target_os = "macos") {
        return home.join("Library/Application Support/Friday/core.db");
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"));
    data.join("friday/core.db")
}

pub struct Store {
    db: Connection,
}

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS tasks (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    request TEXT    NOT NULL,
    state   TEXT    NOT NULL,
    agent   TEXT,
    created INTEGER NOT NULL,
    updated INTEGER NOT NULL,
    result  TEXT
)";

impl Store {
    /// Opens (and creates, with its folder) the store at `path`.
    pub fn open(path: &Path) -> Result<Store, Error> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(Error::Io)?;
        }
        Store::init(Connection::open(path)?)
    }

    /// A throwaway store for tests.
    pub fn in_memory() -> Result<Store, Error> {
        Store::init(Connection::open_in_memory()?)
    }

    fn init(db: Connection) -> Result<Store, Error> {
        db.execute_batch(SCHEMA)?;
        Ok(Store { db })
    }

    pub fn add(&self, request: &str, now: i64) -> Result<Task, Error> {
        let request = request.trim();
        if request.is_empty() {
            return Err(Error::EmptyRequest);
        }
        self.db.execute(
            "INSERT INTO tasks (request, state, created, updated) VALUES (?1, ?2, ?3, ?3)",
            params![request, State::Queued.as_str(), now],
        )?;
        self.get(self.db.last_insert_rowid())
    }

    pub fn get(&self, id: i64) -> Result<Task, Error> {
        self.db
            .query_row(
                "SELECT id, request, state, agent, created, updated, result FROM tasks WHERE id = ?1",
                [id],
                row_to_task,
            )
            .optional()?
            .ok_or(Error::NotFound(id))
    }

    /// All tasks, newest first.
    pub fn list(&self) -> Result<Vec<Task>, Error> {
        let mut stmt = self.db.prepare(
            "SELECT id, request, state, agent, created, updated, result FROM tasks ORDER BY id DESC",
        )?;
        let rows = stmt.query_map([], row_to_task)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Moves a task to `next`, rejecting illegal moves. `result` replaces the
    /// stored result when given.
    pub fn transition(
        &self,
        id: i64,
        next: State,
        result: Option<&str>,
        now: i64,
    ) -> Result<Task, Error> {
        let task = self.get(id)?;
        if !task.state.can_move_to(next) {
            return Err(Error::IllegalMove {
                id,
                from: task.state,
                to: next,
            });
        }
        // The state check in WHERE keeps two writers from both moving the task.
        let changed = self.db.execute(
            "UPDATE tasks SET state = ?1, updated = ?2, result = COALESCE(?3, result)
             WHERE id = ?4 AND state = ?5",
            params![next.as_str(), now, result, id, task.state.as_str()],
        )?;
        if changed == 0 {
            let now_state = self.get(id)?.state;
            return Err(Error::IllegalMove {
                id,
                from: now_state,
                to: next,
            });
        }
        self.get(id)
    }

    pub fn set_agent(&self, id: i64, agent: &str, now: i64) -> Result<Task, Error> {
        let changed = self.db.execute(
            "UPDATE tasks SET agent = ?1, updated = ?2 WHERE id = ?3",
            params![agent, now, id],
        )?;
        if changed == 0 {
            return Err(Error::NotFound(id));
        }
        self.get(id)
    }

    /// The database, for other tables that live next to the tasks.
    pub(crate) fn conn(&self) -> &Connection {
        &self.db
    }

    pub fn cancel(&self, id: i64, now: i64) -> Result<Task, Error> {
        self.transition(id, State::Cancelled, None, now)
    }
}

fn row_to_task(row: &rusqlite::Row<'_>) -> rusqlite::Result<Task> {
    let state: String = row.get(2)?;
    Ok(Task {
        id: row.get(0)?,
        request: row.get(1)?,
        // An unknown state written by a newer Friday reads as failed, never as runnable.
        state: State::parse(&state).unwrap_or(State::Failed),
        agent: row.get(3)?,
        created: row.get(4)?,
        updated: row.get(5)?,
        result: row.get(6)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use State::*;

    #[test]
    fn happy_path_to_done() {
        let store = Store::in_memory().unwrap();
        let t = store.add("  build me a website  ", 10).unwrap();
        assert_eq!(
            (t.id, t.state, t.request.as_str()),
            (1, Queued, "build me a website")
        );
        for next in [Planning, WaitingForYou, Running, Checking] {
            store.transition(t.id, next, None, 11).unwrap();
        }
        store.set_agent(t.id, "claude-code", 12).unwrap();
        let done = store
            .transition(t.id, Done, Some("site ready"), 13)
            .unwrap();
        assert_eq!(done.state, Done);
        assert_eq!(done.agent.as_deref(), Some("claude-code"));
        assert_eq!(done.result.as_deref(), Some("site ready"));
        assert_eq!((done.created, done.updated), (10, 13));
    }

    #[test]
    fn illegal_moves_are_rejected_and_change_nothing() {
        let store = Store::in_memory().unwrap();
        let t = store.add("x", 1).unwrap();
        for bad in [Running, Checking, Done, Failed, WaitingForYou, Queued] {
            assert!(matches!(
                store.transition(t.id, bad, None, 2),
                Err(Error::IllegalMove { from: Queued, .. })
            ));
        }
        assert_eq!(store.get(t.id).unwrap().state, Queued);
        assert_eq!(store.get(t.id).unwrap().updated, 1);
    }

    #[test]
    fn final_states_never_move() {
        let store = Store::in_memory().unwrap();
        let t = store.add("x", 1).unwrap();
        store.cancel(t.id, 2).unwrap();
        for next in State::ALL {
            assert!(store.transition(t.id, next, None, 3).is_err(), "{next:?}");
        }
        for from in [Done, Failed, Cancelled] {
            assert!(State::ALL.iter().all(|&n| !from.can_move_to(n)));
        }
    }

    #[test]
    fn transition_table() {
        let legal = [
            (Queued, Planning),
            (Planning, WaitingForYou),
            (Planning, Running),
            (Planning, Failed),
            (WaitingForYou, Running),
            (WaitingForYou, Planning),
            (Running, Checking),
            (Running, WaitingForYou),
            (Running, Failed),
            (Checking, Done),
            (Checking, Failed),
            (Checking, Running),
        ];
        for from in State::ALL {
            for to in State::ALL {
                let expected = legal.contains(&(from, to)) || (!from.is_final() && to == Cancelled);
                assert_eq!(from.can_move_to(to), expected, "{from:?} -> {to:?}");
            }
        }
    }

    #[test]
    fn states_round_trip_as_text() {
        for s in State::ALL {
            assert_eq!(State::parse(s.as_str()), Some(s));
        }
        assert_eq!(State::parse("bogus"), None);
    }

    #[test]
    fn missing_task_and_empty_request() {
        let store = Store::in_memory().unwrap();
        assert!(matches!(store.get(42), Err(Error::NotFound(42))));
        assert!(matches!(store.cancel(42, 1), Err(Error::NotFound(42))));
        assert!(matches!(
            store.set_agent(42, "x", 1),
            Err(Error::NotFound(42))
        ));
        assert!(matches!(store.add("   ", 1), Err(Error::EmptyRequest)));
    }

    #[test]
    fn list_is_newest_first_and_survives_reopen() {
        let dir = std::env::temp_dir().join(format!("friday-tasks-{}", std::process::id()));
        let path = dir.join("nested/core.db");
        {
            let store = Store::open(&path).unwrap();
            store.add("first", 1).unwrap();
            store.add("second", 2).unwrap();
        }
        let store = Store::open(&path).unwrap();
        let ids: Vec<i64> = store.list().unwrap().iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![2, 1]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn default_path_ends_in_core_db() {
        let p = default_db_path();
        assert!(p.ends_with("core.db"));
        assert!(p.to_string_lossy().to_lowercase().contains("friday"));
    }
}
