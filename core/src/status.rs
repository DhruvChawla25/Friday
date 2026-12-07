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
                cost: spec.cost,
            }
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
        "{:<20} {:<10} {:<9} {:<22} {}\n",
        "AGENT", "INSTALLED", "HEADLESS", "LIMIT USED", "COST"
    );
    let ordered = rows
        .iter()
        .filter(|r| r.installed)
        .chain(rows.iter().filter(|r| !r.installed));
    for r in ordered {
        out.push_str(&format!(
            "{:<20} {:<10} {:<9} {:<22} {}\n",
            r.name,
            if r.installed { "yes" } else { "no" },
            if r.headless { "yes" } else { "app only" },
            if r.installed {
                limit_text(&r.limit)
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
    fn rows_serialise_to_json() {
        let rows = collect(&[detected("ollama")], Path::new("/x"), NOW);
        let json = serde_json::to_string(&rows).unwrap();
        assert!(json.contains(r#""id":"ollama","name":"Ollama","installed":true"#));
        assert!(json.contains(r#""kind":"unlimited""#));
    }
}
