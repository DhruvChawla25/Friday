// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Spending guard: a monthly budget (in US dollars, as the AI tools report
//! cost) for paid API use. Each run's reported cost is recorded. At 80% of
//! the budget Friday warns; at 100% paid runs wait for your approval.

use crate::tasks::{Error, Store};
use rusqlite::params;
use std::path::{Path, PathBuf};

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS spend (
    ts      INTEGER NOT NULL,
    month   TEXT    NOT NULL,
    task_id INTEGER,
    agent   TEXT    NOT NULL,
    usd     REAL    NOT NULL
)";

/// Warn from this share of the budget.
pub const WARN_AT: f64 = 0.8;

#[derive(Debug, Clone, PartialEq)]
pub enum Check {
    /// No budget set: nothing is enforced.
    NoBudget,
    Ok {
        spent: f64,
        budget: f64,
    },
    Warn {
        spent: f64,
        budget: f64,
    },
    /// Paid runs need your approval (approval gate `spend`).
    OverBudget {
        spent: f64,
        budget: f64,
    },
}

/// `YYYY-MM` (UTC) for Unix seconds.
pub fn month(ts: i64) -> String {
    crate::audit::date(ts)[..7].to_string()
}

pub struct Ledger<'a> {
    store: &'a Store,
}

impl<'a> Ledger<'a> {
    pub fn new(store: &'a Store) -> Result<Self, Error> {
        store.conn().execute_batch(SCHEMA)?;
        Ok(Ledger { store })
    }

    /// Records one run's cost. Zero, negative or missing costs are ignored.
    pub fn record(
        &self,
        task_id: Option<i64>,
        agent: &str,
        usd: Option<f64>,
        ts: i64,
    ) -> Result<(), Error> {
        let Some(usd) = usd.filter(|u| u.is_finite() && *u > 0.0) else {
            return Ok(());
        };
        self.store.conn().execute(
            "INSERT INTO spend (ts, month, task_id, agent, usd) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![ts, month(ts), task_id, agent, usd],
        )?;
        Ok(())
    }

    /// Total spent in the month that contains `now`.
    pub fn month_total(&self, now: i64) -> Result<f64, Error> {
        Ok(self.store.conn().query_row(
            "SELECT COALESCE(SUM(usd), 0) FROM spend WHERE month = ?1",
            [month(now)],
            |r| r.get(0),
        )?)
    }

    /// Total recorded since `ts` (Unix seconds).
    pub fn total_since(&self, ts: i64) -> Result<f64, Error> {
        Ok(self.store.conn().query_row(
            "SELECT COALESCE(SUM(usd), 0) FROM spend WHERE ts >= ?1",
            [ts],
            |r| r.get(0),
        )?)
    }

    /// Total recorded for one task (all its attempts).
    pub fn task_total(&self, task_id: i64) -> Result<f64, Error> {
        Ok(self.store.conn().query_row(
            "SELECT COALESCE(SUM(usd), 0) FROM spend WHERE task_id = ?1",
            [task_id],
            |r| r.get(0),
        )?)
    }

    pub fn check(&self, budget: Option<f64>, now: i64) -> Result<Check, Error> {
        let Some(budget) = budget.filter(|b| *b > 0.0) else {
            return Ok(Check::NoBudget);
        };
        let spent = self.month_total(now)?;
        Ok(if spent >= budget {
            Check::OverBudget { spent, budget }
        } else if spent >= budget * WARN_AT {
            Check::Warn { spent, budget }
        } else {
            Check::Ok { spent, budget }
        })
    }
}

/// `budget` next to the task database: one number, dollars per month.
pub fn default_budget_file() -> PathBuf {
    crate::tasks::default_db_path().with_file_name("budget")
}

pub fn read_budget(path: &Path) -> Option<f64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// One line for the user.
pub fn explain(check: &Check) -> String {
    match check {
        Check::NoBudget => "No monthly budget set (fridayd budget set <dollars>).".into(),
        Check::Ok { spent, budget } => format!("Spent ${spent:.2} of ${budget:.2} this month."),
        Check::Warn { spent, budget } => format!(
            "Spent ${spent:.2} of ${budget:.2} this month ({:.0}%). Paid runs will ask you at 100%.",
            100.0 * spent / budget
        ),
        Check::OverBudget { spent, budget } => format!(
            "Monthly budget reached: ${spent:.2} of ${budget:.2}. Paid runs wait for your approval; free and local AIs still run."
        ),
    }
}

/// `fridayd budget [set <dollars> | off]`.
pub fn run_cli(store: &Store, file: &Path, args: &[String], now: i64) -> Result<String, String> {
    match args.first().map(String::as_str) {
        Some("set") => {
            let amount: f64 = args
                .get(1)
                .and_then(|a| a.trim_start_matches('$').parse().ok())
                .filter(|a: &f64| a.is_finite() && *a > 0.0)
                .ok_or("USAGE: fridayd budget set <dollars per month>")?;
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            std::fs::write(file, format!("{amount}\n")).map_err(|e| e.to_string())?;
            Ok(format!("Monthly budget set to ${amount:.2}.\n"))
        }
        Some("off") => {
            let _ = std::fs::remove_file(file);
            Ok("Monthly budget removed.\n".into())
        }
        None => {
            let ledger = Ledger::new(store).map_err(|e| e.to_string())?;
            let check = ledger
                .check(read_budget(file), now)
                .map_err(|e| e.to_string())?;
            Ok(format!("{}\n", explain(&check)))
        }
        _ => Err("USAGE: fridayd budget [set <dollars> | off]".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEC_12: i64 = 1_797_033_600; // 2026-12-12 00:00 UTC
    const JAN_1: i64 = 1_798_761_600; // 2027-01-01 00:00 UTC

    #[test]
    fn months() {
        assert_eq!(month(DEC_12), "2026-12");
        assert_eq!(month(JAN_1), "2027-01");
        assert_eq!(month(JAN_1 - 1), "2026-12");
    }

    #[test]
    fn budget_levels() {
        let store = Store::in_memory().unwrap();
        let ledger = Ledger::new(&store).unwrap();
        assert_eq!(ledger.check(None, DEC_12).unwrap(), Check::NoBudget);
        ledger
            .record(Some(1), "claude-code", Some(3.0), DEC_12)
            .unwrap();
        ledger.record(Some(2), "claude-code", None, DEC_12).unwrap();
        ledger
            .record(Some(3), "opencode", Some(0.0), DEC_12)
            .unwrap();
        ledger
            .record(Some(4), "opencode", Some(f64::NAN), DEC_12)
            .unwrap();
        assert_eq!(ledger.month_total(DEC_12).unwrap(), 3.0);
        assert_eq!(ledger.task_total(1).unwrap(), 3.0);
        assert_eq!(ledger.task_total(2).unwrap(), 0.0);
        assert!(matches!(
            ledger.check(Some(10.0), DEC_12).unwrap(),
            Check::Ok { .. }
        ));
        ledger
            .record(Some(5), "codex", Some(5.5), DEC_12 + 60)
            .unwrap();
        assert!(matches!(
            ledger.check(Some(10.0), DEC_12).unwrap(),
            Check::Warn { .. }
        ));
        ledger
            .record(Some(6), "codex", Some(1.5), DEC_12 + 120)
            .unwrap();
        assert_eq!(
            ledger.check(Some(10.0), DEC_12).unwrap(),
            Check::OverBudget {
                spent: 10.0,
                budget: 10.0
            }
        );
        // A new month starts from zero.
        assert_eq!(ledger.month_total(JAN_1).unwrap(), 0.0);
        assert!(matches!(
            ledger.check(Some(10.0), JAN_1).unwrap(),
            Check::Ok { .. }
        ));
    }

    #[test]
    fn cli_and_text() {
        let store = Store::in_memory().unwrap();
        let file = std::env::temp_dir()
            .join(format!("friday-budget-{}", std::process::id()))
            .join("budget");
        let _ = std::fs::remove_file(&file);
        assert!(
            run_cli(&store, &file, &[], DEC_12)
                .unwrap()
                .starts_with("No monthly budget")
        );
        assert_eq!(
            run_cli(&store, &file, &["set".into(), "$20".into()], DEC_12).unwrap(),
            "Monthly budget set to $20.00.\n"
        );
        assert_eq!(read_budget(&file), Some(20.0));
        assert_eq!(
            run_cli(&store, &file, &[], DEC_12).unwrap(),
            "Spent $0.00 of $20.00 this month.\n"
        );
        assert!(run_cli(&store, &file, &["set".into(), "-5".into()], DEC_12).is_err());
        run_cli(&store, &file, &["off".into()], DEC_12).unwrap();
        assert_eq!(read_budget(&file), None);
        assert!(
            explain(&Check::OverBudget {
                spent: 12.0,
                budget: 10.0
            })
            .contains("free and local AIs still run")
        );
    }
}
