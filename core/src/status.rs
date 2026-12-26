// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! `fridayd status`: one row per catalogued AI with whether it is installed,
//! whether Friday can run it headless, how much of its limit is used, and
//! what it costs.

use crate::agents::{self, CATALOG, Control, Cost, DetectedAgent};
use crate::limits::{self, Limit};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    pub id: &'static str,
    pub name: &'static str,
    pub installed: bool,
    pub headless: bool,
    pub limit: Limit,
    /// The limit as shown, with reset times.
    pub limit_text: String,
    pub cost: Cost,
}

/// Builds the rows for every catalog entry, in catalog order. Limits are only
/// read for installed agents; the rest are `Unknown`.
pub fn collect(found: &[DetectedAgent], home: &Path, now: i64) -> Vec<Row> {
    CATALOG
        .iter()
        .map(|spec| {
            let detected = found.iter().find(|a| a.id == spec.id);
            Row {
                id: spec.id,
                name: spec.name,
                installed: detected.is_some(),
                headless: detected.map_or(spec.control != Control::AppOnly, |a| a.headless),
                limit: if detected.is_some() {
                    limits::for_agent(spec.id, home, now)
                } else {
                    Limit::Unknown
                },
                limit_text: String::new(),
                cost: spec.cost,
            }
        })
        .map(|mut r: Row| {
            r.limit_text = limit_text_at(&r.limit, now);
            r
        })
        .collect()
}

/// Reads the real machine.
pub fn collect_system() -> Vec<Row> {
    let found = agents::detect(&agents::Environment::from_system());
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    collect(&found, &home, limits::now())
}

/// "in 2h 10m" / "in 25m" for a reset time, or `None` if it has passed.
pub fn resets_in(resets_at: Option<i64>, now: i64) -> Option<String> {
    let secs = resets_at? - now;
    if secs <= 0 {
        return None;
    }
    let mins = (secs + 59) / 60;
    Some(if mins >= 24 * 60 {
        format!("in {}d {}h", mins / (24 * 60), (mins % (24 * 60)) / 60)
    } else if mins >= 60 {
        format!("in {}h {:02}m", mins / 60, mins % 60)
    } else {
        format!("in {mins}m")
    })
}

/// Like [`limit_text`], with when each busy window resets:
/// "34% 5h (resets in 2h 10m) · 41% 7d".
pub fn limit_text_at(limit: &Limit, now: i64) -> String {
    let Limit::Known {
        five_hour,
        seven_day,
        stale,
    } = limit
    else {
        return limit_text(limit);
    };
    let part = |w: &Option<crate::limits::Window>, name: &str| {
        w.map(|w| match resets_in(w.resets_at, now) {
            Some(when) if w.used_percent > 0.0 => {
                format!("{:.0}% {name} (resets {when})", w.used_percent)
            }
            _ => format!("{:.0}% {name}", w.used_percent),
        })
    };
    let mut text = [part(five_hour, "5h"), part(seven_day, "7d")]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    if *stale {
        text.push_str(" (old)");
    }
    text
}

/// "23% 5h · 41% 7d", "unlimited", "unknown"; "(old)" when stale.
pub fn limit_text(limit: &Limit) -> String {
    match limit {
        Limit::Unlimited => "unlimited".into(),
        Limit::Unknown => "unknown".into(),
        Limit::Known {
            five_hour,
            seven_day,
            stale,
        } => {
            let mut parts = Vec::new();
            if let Some(w) = five_hour {
                parts.push(format!("{:.0}% 5h", w.used_percent));
            }
            if let Some(w) = seven_day {
                parts.push(format!("{:.0}% 7d", w.used_percent));
            }
            let mut text = parts.join(" · ");
            if *stale {
                text.push_str(" (old)");
            }
            text
        }
    }
}

fn cost_text(cost: Cost) -> &'static str {
    match cost {
        Cost::Local => "free (local)",
        Cost::FreeTier => "free tier",
        Cost::Plan => "your plan",
    }
}

/// The plain-text table, installed agents first.
pub fn render(rows: &[Row]) -> String {
    let mut out = format!(
        "{:<20} {:<10} {:<9} {:<36} {}\n",
        "AGENT", "INSTALLED", "HEADLESS", "LIMIT USED", "COST"
    );
    let ordered = rows
        .iter()
        .filter(|r| r.installed)
        .chain(rows.iter().filter(|r| !r.installed));
    for r in ordered {
        out.push_str(&format!(
            "{:<20} {:<10} {:<9} {:<36} {}\n",
            r.name,
            if r.installed { "yes" } else { "no" },
            if r.headless { "yes" } else { "app only" },
            if r.installed {
                r.limit_text.clone()
            } else {
                "-".into()
            },
            cost_text(r.cost),
        ));
    }
    if !rows.iter().any(|r| r.installed) {
        out.push_str("\nNo AI agents found. Install Claude Code, OpenCode or Ollama to start.\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::Window;
    use std::path::PathBuf;

    const NOW: i64 = 1_765_000_000;

    fn detected(id: &str) -> DetectedAgent {
        let spec = agents::spec(id).unwrap();
        DetectedAgent {
            id: spec.id,
            name: spec.name,
            binary: Some(PathBuf::from("/bin/x")),
            app: None,
            control: spec.control,
            headless: spec.control != Control::AppOnly,
            cost: spec.cost,
            strengths: spec.strengths,
        }
    }

    #[test]
    fn no_agents_lists_whole_catalog_as_missing() {
        let rows = collect(&[], Path::new("/nonexistent-friday-home"), NOW);
        assert_eq!(rows.len(), CATALOG.len());
        assert!(
            rows.iter()
                .all(|r| !r.installed && r.limit == Limit::Unknown)
        );
        let text = render(&rows);
        assert!(text.contains("No AI agents found."));
        assert_eq!(
            text.lines().filter(|l| l.contains(" no ")).count(),
            CATALOG.len()
        );
    }

    #[test]
    fn some_agents_come_first_with_limits() {
        let found = [detected("ollama"), detected("claude-code")];
        let rows = collect(&found, Path::new("/nonexistent-friday-home"), NOW);
        let ollama = rows.iter().find(|r| r.id == "ollama").unwrap();
        assert!(ollama.installed);
        assert_eq!(ollama.limit, Limit::Unlimited);
        let text = render(&rows);
        assert!(!text.contains("No AI agents found."));
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[1].starts_with("Claude Code") && lines[1].contains("unknown"));
        assert!(lines[2].starts_with("Ollama") && lines[2].contains("unlimited"));
        assert!(lines[3].contains(" no "));
    }

    #[test]
    fn limit_text_formats() {
        let w = |p| {
            Some(Window {
                used_percent: p,
                resets_at: None,
            })
        };
        let known = |stale| Limit::Known {
            five_hour: w(23.4),
            seven_day: w(41.0),
            stale,
        };
        assert_eq!(limit_text(&known(false)), "23% 5h · 41% 7d");
        assert_eq!(limit_text(&known(true)), "23% 5h · 41% 7d (old)");
        assert_eq!(limit_text(&Limit::Unknown), "unknown");
    }

    #[test]
    fn reset_times() {
        assert_eq!(
            resets_in(Some(NOW + 7800), NOW).as_deref(),
            Some("in 2h 10m")
        );
        assert_eq!(resets_in(Some(NOW + 1500), NOW).as_deref(), Some("in 25m"));
        assert_eq!(
            resets_in(Some(NOW + 3 * 86_400 + 3600), NOW).as_deref(),
            Some("in 3d 1h")
        );
        assert_eq!(resets_in(Some(NOW - 1), NOW), None);
        assert_eq!(resets_in(None, NOW), None);
        let l = Limit::Known {
            five_hour: Some(Window {
                used_percent: 34.0,
                resets_at: Some(NOW + 7800),
            }),
            seven_day: Some(Window {
                used_percent: 41.0,
                resets_at: None,
            }),
            stale: false,
        };
        assert_eq!(limit_text_at(&l, NOW), "34% 5h (resets in 2h 10m) · 41% 7d");
        assert_eq!(limit_text_at(&Limit::Unlimited, NOW), "unlimited");
    }

    #[test]
    fn rows_serialise_to_json() {
        let rows = collect(&[detected("ollama")], Path::new("/x"), NOW);
        let json = serde_json::to_string(&rows).unwrap();
        assert!(json.contains(r#""id":"ollama","name":"Ollama","installed":true"#));
        assert!(json.contains(r#""kind":"unlimited""#));
    }
}
