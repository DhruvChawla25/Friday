// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Study mode: while it is on, only approvals and failures reach your phone.
//! Everything else waits for the daily summary.

use crate::notify::{Kind, Message};
use std::path::{Path, PathBuf};

/// The flag file next to the task database: present = study mode on.
pub fn default_flag() -> PathBuf {
    crate::tasks::default_db_path().with_file_name("study-mode")
}

pub fn is_on(flag: &Path) -> bool {
    is_on_at(flag, crate::limits::now())
}

/// On when the flag file exists, unless it holds a focus timer that has run
/// out (`until <unix seconds>`); an expired timer switches itself off.
pub fn is_on_at(flag: &Path, now: i64) -> bool {
    let Ok(text) = std::fs::read_to_string(flag) else {
        return false;
    };
    match text
        .trim()
        .strip_prefix("until ")
        .and_then(|t| t.parse::<i64>().ok())
    {
        Some(end) if now >= end => {
            let _ = std::fs::remove_file(flag);
            false
        }
        _ => true,
    }
}

/// Seconds left on a focus timer, if one is running.
pub fn focus_left(flag: &Path, now: i64) -> Option<i64> {
    let text = std::fs::read_to_string(flag).ok()?;
    let end: i64 = text.trim().strip_prefix("until ")?.parse().ok()?;
    (end > now).then_some(end - now)
}

/// `fridayd focus [minutes|stop]`: study mode for a while (design §11.9).
pub fn run_focus_cli(flag: &Path, args: &[String], now: i64) -> Result<String, String> {
    match args.first().map(String::as_str) {
        None => Ok(match focus_left(flag, now) {
            Some(secs) => format!(
                "Focus: {} min left. Only approvals and failures notify you.\n",
                (secs + 59) / 60
            ),
            None if is_on_at(flag, now) => {
                "Study mode is on with no timer (fridayd study off to stop).\n".into()
            }
            None => "No focus timer. Start one: fridayd focus 25\n".into(),
        }),
        Some("stop") => {
            if focus_left(flag, now).is_some() {
                set(flag, false).map_err(|e| e.to_string())?;
                Ok("Focus stopped.\n".into())
            } else {
                Ok("No focus timer running.\n".into())
            }
        }
        Some(m) => {
            let minutes: i64 = m
                .parse()
                .ok()
                .filter(|m| (1..=240).contains(m))
                .ok_or("USAGE: fridayd focus <1-240 minutes> | stop")?;
            if is_on_at(flag, now) && focus_left(flag, now).is_none() {
                return Ok("Study mode is already on with no timer.\n".into());
            }
            if let Some(dir) = flag.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            std::fs::write(flag, format!("until {}\n", now + minutes * 60))
                .map_err(|e| e.to_string())?;
            Ok(format!(
                "Focus for {minutes} min: only approvals and failures will notify you.\n"
            ))
        }
    }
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
    fn focus_timer_turns_itself_off() {
        let flag = std::env::temp_dir()
            .join(format!("friday-focus-{}", std::process::id()))
            .join("study-mode");
        let _ = std::fs::remove_file(&flag);
        let a = |x: &str| vec![x.to_string()];
        let t = 1_000_000;
        assert_eq!(
            run_focus_cli(&flag, &[], t).unwrap(),
            "No focus timer. Start one: fridayd focus 25\n"
        );
        assert_eq!(
            run_focus_cli(&flag, &a("25"), t).unwrap(),
            "Focus for 25 min: only approvals and failures will notify you.\n"
        );
        assert!(is_on_at(&flag, t + 60));
        assert_eq!(
            delivery(Kind::Done, is_on_at(&flag, t + 60)),
            Delivery::InSummary
        );
        assert!(
            run_focus_cli(&flag, &[], t + 600)
                .unwrap()
                .starts_with("Focus: 15 min left.")
        );
        assert!(!is_on_at(&flag, t + 25 * 60), "off when the time is up");
        assert!(!flag.exists(), "and the flag is gone");
        run_focus_cli(&flag, &a("10"), t).unwrap();
        assert_eq!(
            run_focus_cli(&flag, &a("stop"), t + 1).unwrap(),
            "Focus stopped.\n"
        );
        assert!(run_focus_cli(&flag, &a("0"), t).is_err());
        assert!(run_focus_cli(&flag, &a("500"), t).is_err());
        set(&flag, true).unwrap();
        assert_eq!(
            run_focus_cli(&flag, &a("25"), t).unwrap(),
            "Study mode is already on with no timer.\n"
        );
        assert!(
            is_on_at(&flag, t + 10_000_000),
            "plain study mode never expires"
        );
        set(&flag, false).unwrap();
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
