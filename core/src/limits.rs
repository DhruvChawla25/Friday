// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! How much of each AI's limit is used. Read only from files the tools (or
//! Friday's own status line script) already write on this machine. When a
//! limit cannot be known offline the answer is `Unknown`, never a guess.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// One limit window (5 hours, 7 days).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Window {
    /// 0–100.
    pub used_percent: f64,
    /// Unix seconds, when the window resets.
    pub resets_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Limit {
    /// Plan windows with their used percentage.
    Known {
        five_hour: Option<Window>,
        seven_day: Option<Window>,
        /// The numbers are older than [`STALE_AFTER_SECS`]; still shown, but the
        /// router should not trust them for "almost at the limit" decisions.
        stale: bool,
    },
    /// Local model: no limit at all.
    Unlimited,
    /// Cannot be known offline.
    Unknown,
}

impl Limit {
    /// The highest used percentage across windows, if known and fresh.
    pub fn pressure(&self) -> Option<f64> {
        match self {
            Limit::Known {
                five_hour,
                seven_day,
                stale: false,
            } => five_hour
                .iter()
                .chain(seven_day.iter())
                .map(|w| w.used_percent)
                .reduce(f64::max),
            Limit::Unlimited => Some(0.0),
            _ => None,
        }
    }
}

/// Status line snapshots older than this (5 min) are marked stale.
pub const STALE_AFTER_SECS: i64 = 300;

/// `~/.claude/friday/rate-limits.json`, written by `Mac/Scripts/friday-statusline.sh`.
pub const CLAUDE_SNAPSHOT: &str = ".claude/friday/rate-limits.json";

#[derive(Deserialize)]
struct SnapshotFile {
    captured_at: Option<f64>,
    rate_limits: Option<RateLimits>,
}

#[derive(Deserialize)]
struct RateLimits {
    five_hour: Option<RawWindow>,
    seven_day: Option<RawWindow>,
}

#[derive(Deserialize)]
struct RawWindow {
    used_percentage: Option<f64>,
    resets_at: Option<f64>,
}

/// Parses Claude Code's limits at time `now` (Unix seconds). `fallback_time`
/// is used when the file has no `captured_at` (e.g. its modification time).
/// A window whose reset time has passed reads as 0 % used.
pub fn parse_claude(json: &str, now: i64, fallback_time: Option<i64>) -> Limit {
    let Ok(file) = serde_json::from_str::<SnapshotFile>(json) else {
        return Limit::Unknown;
    };
    let Some(limits) = file.rate_limits else {
        return Limit::Unknown;
    };
    let window = |raw: Option<RawWindow>| -> Option<Window> {
        let raw = raw?;
        let used = raw.used_percentage.filter(|p| p.is_finite())?;
        let resets_at = raw.resets_at.map(|r| r as i64);
        Some(match resets_at {
            Some(r) if r <= now => Window {
                used_percent: 0.0,
                resets_at: None,
            },
            _ => Window {
                used_percent: used.clamp(0.0, 100.0),
                resets_at,
            },
        })
    };
    let five_hour = window(limits.five_hour);
    let seven_day = window(limits.seven_day);
    if five_hour.is_none() && seven_day.is_none() {
        return Limit::Unknown;
    }
    let captured = file.captured_at.map(|c| c as i64).or(fallback_time);
    let stale = captured.is_none_or(|c| now - c > STALE_AFTER_SECS);
    Limit::Known {
        five_hour,
        seven_day,
        stale,
    }
}

/// Reads Claude Code's limits from the user's home folder.
pub fn read_claude(home: &Path, now: i64) -> Limit {
    let path = home.join(CLAUDE_SNAPSHOT);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Limit::Unknown;
    };
    let modified = std::fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64);
    parse_claude(&text, now, modified)
}

/// Where an agent's limit comes from, by catalog id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Claude Code's status line snapshot ([`CLAUDE_SNAPSHOT`]).
    ClaudeSnapshot,
    /// Runs on this machine: no limit.
    Local,
    /// The tool keeps no plan-limit numbers on disk. OpenCode's local data has
    /// per-message tokens and cost but no quota; Qwen Code and Gemini CLI keep
    /// sessions and settings but their free-tier counters live on the server.
    /// Live numbers need Friday Online (the Mac app's separate helper) later.
    NotOffline,
}

/// The limit source for a catalog id. Unknown ids have no offline source.
pub fn source(agent_id: &str) -> Source {
    match agent_id {
        "claude-code" => Source::ClaudeSnapshot,
        "ollama" | "lm-studio" => Source::Local,
        _ => Source::NotOffline,
    }
}

/// The limit for one agent, from local files only.
pub fn for_agent(agent_id: &str, home: &Path, now: i64) -> Limit {
    match source(agent_id) {
        Source::ClaudeSnapshot => read_claude(home, now),
        Source::Local => Limit::Unlimited,
        Source::NotOffline => Limit::Unknown,
    }
}

/// Current Unix time in seconds.
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_765_000_000;

    fn snapshot(captured: i64, five: f64, five_reset: i64, seven: f64) -> String {
        format!(
            r#"{{"captured_at":{captured},"rate_limits":{{
                "five_hour":{{"used_percentage":{five},"resets_at":{five_reset}}},
                "seven_day":{{"used_percentage":{seven},"resets_at":{}}}}}}}"#,
            NOW + 86_400
        )
    }

    #[test]
    fn reads_fresh_snapshot() {
        let limit = parse_claude(&snapshot(NOW - 60, 23.0, NOW + 3600, 41.0), NOW, None);
        let Limit::Known {
            five_hour,
            seven_day,
            stale,
        } = &limit
        else {
            panic!("{limit:?}")
        };
        assert!(!stale);
        assert_eq!(five_hour.unwrap().used_percent, 23.0);
        assert_eq!(five_hour.unwrap().resets_at, Some(NOW + 3600));
        assert_eq!(seven_day.unwrap().used_percent, 41.0);
        assert_eq!(limit.pressure(), Some(41.0));
    }

    #[test]
    fn old_snapshot_is_stale_and_has_no_pressure() {
        let limit = parse_claude(&snapshot(NOW - 600, 90.0, NOW + 3600, 10.0), NOW, None);
        assert!(matches!(limit, Limit::Known { stale: true, .. }));
        assert_eq!(limit.pressure(), None);
    }

    #[test]
    fn window_past_its_reset_reads_as_zero() {
        let limit = parse_claude(&snapshot(NOW - 10, 95.0, NOW - 1, 50.0), NOW, None);
        let Limit::Known { five_hour, .. } = limit else {
            panic!()
        };
        assert_eq!(five_hour.unwrap().used_percent, 0.0);
        assert_eq!(five_hour.unwrap().resets_at, None);
    }

    #[test]
    fn falls_back_to_file_time_without_captured_at() {
        let json = r#"{"rate_limits":{"five_hour":{"used_percentage":5}}}"#;
        assert!(matches!(
            parse_claude(json, NOW, Some(NOW - 30)),
            Limit::Known { stale: false, .. }
        ));
        assert!(matches!(
            parse_claude(json, NOW, None),
            Limit::Known { stale: true, .. }
        ));
    }

    #[test]
    fn garbage_or_missing_limits_are_unknown() {
        assert_eq!(parse_claude("not json", NOW, None), Limit::Unknown);
        assert_eq!(
            parse_claude(r#"{"captured_at":1}"#, NOW, None),
            Limit::Unknown
        );
        assert_eq!(
            parse_claude(r#"{"rate_limits":{}}"#, NOW, None),
            Limit::Unknown
        );
        assert_eq!(
            read_claude(Path::new("/nonexistent-friday-home"), NOW),
            Limit::Unknown
        );
    }

    #[test]
    fn per_agent_sources() {
        let home = std::env::temp_dir().join(format!("friday-limits-{}", std::process::id()));
        let dir = home.join(".claude/friday");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("rate-limits.json"),
            snapshot(NOW - 5, 12.0, NOW + 60, 30.0),
        )
        .unwrap();
        assert_eq!(for_agent("claude-code", &home, NOW).pressure(), Some(30.0));
        assert_eq!(for_agent("ollama", &home, NOW), Limit::Unlimited);
        assert_eq!(for_agent("lm-studio", &home, NOW), Limit::Unlimited);
        for id in ["opencode", "qwen-code", "gemini-cli", "no-such-agent"] {
            assert_eq!(for_agent(id, &home, NOW), Limit::Unknown, "{id}");
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn every_catalog_agent_has_a_source() {
        for spec in crate::agents::CATALOG {
            let expected_local = spec.cost == crate::agents::Cost::Local;
            assert_eq!(
                source(spec.id) == Source::Local,
                expected_local,
                "{}",
                spec.id
            );
        }
    }

    #[test]
    fn unlimited_has_zero_pressure() {
        assert_eq!(Limit::Unlimited.pressure(), Some(0.0));
        assert_eq!(Limit::Unknown.pressure(), None);
    }
}
