// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! The audit log: one JSON line per action, one file per day
//! (`audit/YYYY-MM-DD.jsonl` next to the task database). Secrets are masked
//! before anything is written, and files older than 30 days are deleted.

use crate::redact;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Days of audit files to keep.
pub const KEEP_DAYS: i64 = 30;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Unix seconds.
    pub ts: i64,
    pub task_id: Option<i64>,
    /// Who acted: "friday", "you", or an agent id.
    pub actor: String,
    /// What happened: "task_added", "agent_started", "approved", "command", …
    pub action: String,
    pub detail: String,
}

/// `audit/` next to the task database.
pub fn default_dir() -> PathBuf {
    crate::tasks::default_db_path().with_file_name("audit")
}

/// `YYYY-MM-DD` (UTC) for Unix seconds.
pub fn date(ts: i64) -> String {
    let days = ts.div_euclid(86_400);
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

pub struct AuditLog {
    dir: PathBuf,
    secrets: Vec<String>,
}

impl AuditLog {
    pub fn new(dir: PathBuf, secrets: Vec<String>) -> Self {
        AuditLog { dir, secrets }
    }

    fn file_for(&self, ts: i64) -> PathBuf {
        self.dir.join(format!("{}.jsonl", date(ts)))
    }

    /// Appends one entry (detail redacted) and drops files past [`KEEP_DAYS`].
    pub fn record(&self, mut entry: Entry) -> std::io::Result<()> {
        entry.detail = redact::redact(&entry.detail, &self.secrets);
        std::fs::create_dir_all(&self.dir)?;
        let mut line = serde_json::to_string(&entry).map_err(std::io::Error::other)?;
        line.push('\n');
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.file_for(entry.ts))?
            .write_all(line.as_bytes())?;
        self.rotate(entry.ts)?;
        Ok(())
    }

    /// Deletes day files older than [`KEEP_DAYS`] before `now`.
    pub fn rotate(&self, now: i64) -> std::io::Result<usize> {
        let oldest_kept = date(now - (KEEP_DAYS - 1) * 86_400);
        let mut removed = 0;
        for entry in std::fs::read_dir(&self.dir)?.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if let Some(day) = name.strip_suffix(".jsonl")
                && is_date(day)
                && day < oldest_kept.as_str()
            {
                std::fs::remove_file(entry.path())?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// Every entry in the kept files, oldest first (unreadable lines skipped).
    pub fn read_all(&self) -> Vec<Entry> {
        let mut files: Vec<PathBuf> = std::fs::read_dir(&self.dir)
            .map(|d| d.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        files.sort();
        files.iter().flat_map(|f| read_file(f)).collect()
    }
}

/// Which entries `fridayd audit` shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Filter {
    pub task_id: Option<i64>,
    /// Only the last N days.
    pub days: Option<i64>,
    /// At most this many, newest kept (default 20).
    pub limit: Option<usize>,
}

/// Applies the filter; keeps time order, newest last.
pub fn filter(entries: &[Entry], f: Filter, now: i64) -> Vec<&Entry> {
    let since = f.days.map(|d| now - d * 86_400);
    let picked: Vec<&Entry> = entries
        .iter()
        .filter(|e| f.task_id.is_none_or(|id| e.task_id == Some(id)))
        .filter(|e| since.is_none_or(|s| e.ts >= s))
        .collect();
    let limit = f.limit.unwrap_or(20);
    picked[picked.len().saturating_sub(limit)..].to_vec()
}

/// One line per entry: `2026-12-11 14:03  task 7  claude-code  agent_ran  finished`.
pub fn render(entries: &[&Entry]) -> String {
    if entries.is_empty() {
        return "Nothing in the audit log for that.\n".into();
    }
    entries
        .iter()
        .map(|e| {
            let secs = e.ts.rem_euclid(86_400);
            let task = e
                .task_id
                .map(|t| format!("task {t}"))
                .unwrap_or_else(|| "-".into());
            format!(
                "{} {:02}:{:02}  {:<8} {:<12} {:<14} {}\n",
                date(e.ts),
                secs / 3600,
                (secs % 3600) / 60,
                task,
                e.actor,
                e.action,
                e.detail.replace('\n', " ")
            )
        })
        .collect()
}

/// `fridayd audit [--task N] [--days N] [--limit N]`.
pub fn parse_args(args: &[String]) -> Result<Filter, String> {
    let mut f = Filter::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| -> Result<i64, String> {
            it.next()
                .and_then(|v| v.parse().ok())
                .filter(|v: &i64| *v > 0)
                .ok_or(format!("{name} needs a positive number"))
        };
        match a.as_str() {
            "--task" => f.task_id = Some(value("--task")?),
            "--days" => f.days = Some(value("--days")?),
            "--limit" => f.limit = Some(value("--limit")? as usize),
            other => {
                return Err(format!(
                    "unknown option {other}. USAGE: fridayd audit [--task N] [--days N] [--limit N]"
                ));
            }
        }
    }
    Ok(f)
}

fn read_file(path: &Path) -> Vec<Entry> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

fn is_date(s: &str) -> bool {
    s.len() == 10
        && s.chars().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                c == '-'
            } else {
                c.is_ascii_digit()
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400;
    // 2026-12-11 00:00:00 UTC
    const T: i64 = 1_796_947_200;

    fn log(tag: &str, secrets: &[&str]) -> AuditLog {
        let dir = std::env::temp_dir().join(format!("friday-audit-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        AuditLog::new(dir, secrets.iter().map(|s| s.to_string()).collect())
    }

    fn entry(ts: i64, detail: &str) -> Entry {
        Entry {
            ts,
            task_id: Some(1),
            actor: "claude-code".into(),
            action: "command".into(),
            detail: detail.into(),
        }
    }

    #[test]
    fn dates_are_utc_calendar_days() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(T), "2026-12-11");
        assert_eq!(date(T - 1), "2026-12-10");
        assert_eq!(date(951_782_400), "2000-02-29");
    }

    #[test]
    fn records_json_lines_with_secrets_masked() {
        let log = log("write", &["hunter2-secret"]);
        log.record(entry(T + 10, "export TOKEN=hunter2-secret"))
            .unwrap();
        log.record(entry(
            T + 20,
            "git push with ghp_0123456789abcdefABCDEF0123456789abcd",
        ))
        .unwrap();
        let file = log.dir.join("2026-12-11.jsonl");
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(!text.contains("hunter2-secret") && !text.contains("ghp_0123"));
        let all = log.read_all();
        assert_eq!(all[0].detail, "export TOKEN=[secret]");
        assert_eq!(all[1].actor, "claude-code");
        let _ = std::fs::remove_dir_all(&log.dir);
    }

    #[test]
    fn filtering_and_text() {
        let mk = |ts, task, action: &str| Entry {
            ts,
            task_id: task,
            actor: "friday".into(),
            action: action.into(),
            detail: "multi\nline".into(),
        };
        let all = vec![
            mk(T - 3 * DAY, Some(1), "task_added"),
            mk(T - DAY + 3600 * 14 + 60 * 3, Some(7), "routed"),
            mk(T + 60, None, "deploy"),
            mk(T + 120, Some(7), "done"),
        ];
        let f = |args: &[&str]| {
            parse_args(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap()
        };
        let picked = filter(&all, f(&["--task", "7"]), T + 200);
        assert_eq!(
            picked.iter().map(|e| e.action.as_str()).collect::<Vec<_>>(),
            vec!["routed", "done"]
        );
        assert_eq!(filter(&all, f(&["--days", "2"]), T + 200).len(), 3);
        let last = filter(&all, f(&["--limit", "1"]), T + 200);
        assert_eq!(last[0].action, "done");
        assert_eq!(
            render(&filter(&all, f(&["--task", "7", "--limit", "1"]), T + 200)),
            "2026-12-11 00:02  task 7   friday       done           multi line\n"
        );
        assert_eq!(render(&[]), "Nothing in the audit log for that.\n");
        assert!(parse_args(&["--task".into()]).is_err());
        assert!(parse_args(&["--days".into(), "-1".into()]).is_err());
        assert!(parse_args(&["--oops".into()]).is_err());
    }

    #[test]
    fn keeps_thirty_days() {
        let log = log("rotate", &[]);
        for back in [0, 1, 29, 30, 45] {
            log.record(entry(T - back * DAY, &format!("{back} days ago")))
                .unwrap();
        }
        // Each write rotates relative to its own time; rotate once more at T.
        log.rotate(T).unwrap();
        let kept: Vec<String> = log.read_all().into_iter().map(|e| e.detail).collect();
        assert_eq!(kept, vec!["29 days ago", "1 days ago", "0 days ago"]);
        std::fs::write(log.dir.join("notes.txt"), "keep me").unwrap();
        log.rotate(T + 100 * DAY).unwrap();
        assert!(
            log.dir.join("notes.txt").exists(),
            "only audit files are removed"
        );
        let _ = std::fs::remove_dir_all(&log.dir);
    }
}
