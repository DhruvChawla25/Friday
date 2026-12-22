// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Study mode: while it is on, only approvals and failures reach your phone.
//! Everything else waits for the daily summary.

use crate::notify::{Kind, Message};
use std::path::{Path, PathBuf};

/// The flag file next to the task database: present = study mode on, until the
/// time written in it, if any.
pub fn default_flag() -> PathBuf {
    crate::tasks::default_db_path().with_file_name("study-mode")
}

pub fn is_on(flag: &Path) -> bool {
    is_on_at(flag, crate::limits::now())
}

fn is_on_at(flag: &Path, now: i64) -> bool {
    let until = std::fs::read_to_string(flag)
        .ok()
        .and_then(|text| text.trim().strip_prefix("until ")?.parse::<i64>().ok());
    flag.exists() && until.is_none_or(|until| now < until)
}

/// Turns it on until `until` (Unix seconds); then it counts as off.
pub fn set_until(flag: &Path, until: i64) -> std::io::Result<()> {
    set(flag, true)?;
    std::fs::write(flag, format!("until {until}\n"))
}

pub fn set(flag: &Path, on: bool) -> std::io::Result<()> {
    if on {
        if let Some(dir) = flag.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(flag, "on\n")
    } else {
        match std::fs::remove_file(flag) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// Send to the phone now.
    Now,
    /// Hold for the daily summary.
    InSummary,
}

/// When a message should be delivered.
pub fn delivery(kind: Kind, study_mode: bool) -> Delivery {
    match (kind, study_mode) {
        (Kind::Approval | Kind::Failed | Kind::Summary, _) => Delivery::Now,
        (Kind::Done, true) => Delivery::InSummary,
        (Kind::Done, false) => Delivery::Now,
    }
}

/// Splits messages into those to send now and those held for the summary.
pub fn sort(messages: Vec<Message>, study_mode: bool) -> (Vec<Message>, Vec<Message>) {
    messages
        .into_iter()
        .partition(|m| delivery(m.kind, study_mode) == Delivery::Now)
}

/// `fridayd study on|off|status`.
pub fn run_cli(flag: &Path, args: &[String]) -> Result<String, String> {
    match args.first().map(String::as_str) {
        Some("on") => {
            set(flag, true).map_err(|e| e.to_string())?;
            Ok("Study mode on: only approvals and failures will notify you.\n".into())
        }
        Some("off") => {
            set(flag, false).map_err(|e| e.to_string())?;
            Ok("Study mode off: you will be notified when tasks finish too.\n".into())
        }
        Some("status") | None => Ok(format!(
            "Study mode is {}.\n",
            if is_on(flag) { "on" } else { "off" }
        )),
        _ => Err("USAGE: fridayd study on|off|status".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(kind: Kind) -> Message {
        Message {
            kind,
            title: format!("{kind:?}"),
            body: String::new(),
            task_id: None,
        }
    }

    #[test]
    fn study_mode_holds_only_finished_tasks() {
        assert_eq!(delivery(Kind::Approval, true), Delivery::Now);
        assert_eq!(delivery(Kind::Failed, true), Delivery::Now);
        assert_eq!(delivery(Kind::Done, true), Delivery::InSummary);
        assert_eq!(delivery(Kind::Summary, true), Delivery::Now);
        assert_eq!(delivery(Kind::Done, false), Delivery::Now);
        let all = vec![
            msg(Kind::Done),
            msg(Kind::Approval),
            msg(Kind::Failed),
            msg(Kind::Done),
        ];
        let (now, later) = sort(all.clone(), true);
        assert_eq!(
            now.iter().map(|m| m.kind).collect::<Vec<_>>(),
            vec![Kind::Approval, Kind::Failed]
        );
        assert_eq!(later.len(), 2);
        assert_eq!(sort(all, false).0.len(), 4);
    }

    #[test]
    fn study_mode_can_end_by_itself() {
        let flag = std::env::temp_dir()
            .join(format!("friday-study-until-{}", std::process::id()))
            .join("study-mode");
        set_until(&flag, 1_000).unwrap();
        assert!(is_on_at(&flag, 999));
        assert!(!is_on_at(&flag, 1_000));
        // Turning it on again without a time clears the old one.
        set(&flag, true).unwrap();
        assert!(is_on_at(&flag, 1_000));
        let _ = std::fs::remove_dir_all(flag.parent().unwrap());
    }

    #[test]
    fn flag_file_and_cli() {
        let flag = std::env::temp_dir()
            .join(format!("friday-study-{}", std::process::id()))
            .join("study-mode");
        let _ = std::fs::remove_file(&flag);
        assert_eq!(run_cli(&flag, &[]).unwrap(), "Study mode is off.\n");
        run_cli(&flag, &["on".into()]).unwrap();
        assert!(is_on(&flag));
        assert_eq!(
            run_cli(&flag, &["status".into()]).unwrap(),
            "Study mode is on.\n"
        );
        run_cli(&flag, &["off".into()]).unwrap();
        run_cli(&flag, &["off".into()]).unwrap();
        assert!(!is_on(&flag));
        assert!(run_cli(&flag, &["maybe".into()]).is_err());
    }
}
