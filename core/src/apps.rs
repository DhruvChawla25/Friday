// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Your app list: the apps you made, where they run (usually the Arch
//! server over Tailscale), and how to start and stop them. Friday matches
//! "open my expense tracker" or "stop the coffee site" to an app and an
//! action. Running the commands on the server comes with T41.
//!
//! `apps.txt`, one app per line, fields separated by `|`:
//! `expense-tracker | http://arch-laptop:8081 | docker compose -f ~/apps/expenses/compose.yaml up -d | docker compose -f ~/apps/expenses/compose.yaml down`
//!
//! An optional fifth field is where the app really listens on the server,
//! e.g. `127.0.0.1:3001`; Caddy then serves it at the address in field two,
//! on Tailscale only (T64).

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    pub name: String,
    pub url: String,
    pub start: String,
    pub stop: String,
    /// Where the app listens on the server (loopback), if Caddy fronts it.
    pub upstream: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Start it if needed, then open its address.
    Open,
    Start,
    Stop,
    Restart,
    Status,
}

/// `apps.txt` next to the task database.
pub fn default_file() -> PathBuf {
    crate::tasks::default_db_path().with_file_name("apps.txt")
}

/// Reads the list; bad lines are reported, not guessed.
pub fn parse(text: &str) -> (Vec<App>, Vec<String>) {
    let mut apps = Vec::new();
    let mut errors = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('|').map(str::trim).collect();
        let ok_name = parts.first().is_some_and(|n| {
            !n.is_empty()
                && n.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        });
        let upstream_ok = parts.get(4).is_none_or(|u| is_loopback_upstream(u));
        if !(4..=5).contains(&parts.len()) || !ok_name || !parts[1].starts_with("http") {
            errors.push(format!(
                "line {}: expected \"name | http://address | start command | stop command [| 127.0.0.1:port]\"",
                i + 1
            ));
            continue;
        }
        if !upstream_ok {
            errors.push(format!(
                "line {}: the fifth field must be 127.0.0.1:<port> or localhost:<port>",
                i + 1
            ));
            continue;
        }
        if apps.iter().any(|a: &App| a.name == parts[0]) {
            errors.push(format!("line {}: \"{}\" is listed twice", i + 1, parts[0]));
            continue;
        }
        apps.push(App {
            name: parts[0].into(),
            url: parts[1].into(),
            start: parts[2].into(),
            stop: parts[3].into(),
            upstream: parts.get(4).map(|u| u.to_string()),
        });
    }
    (apps, errors)
}

/// Caddy only forwards to apps on this machine's loopback address.
pub fn is_loopback_upstream(u: &str) -> bool {
    u.rsplit_once(':').is_some_and(|(h, p)| {
        matches!(h, "127.0.0.1" | "localhost") && p.parse::<u16>().is_ok_and(|p| p > 0)
    })
}

fn action_of(text: &str) -> Option<Action> {
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).collect();
    let has = |w: &str| words.contains(&w);
    if has("restart") || has("reboot") {
        Some(Action::Restart)
    } else if has("stop") || has("close") || has("band") || text.contains("shut down") {
        Some(Action::Stop)
    } else if has("running") || has("status") || has("up") || has("down") {
        Some(Action::Status)
    } else if has("start") || has("run") || has("chalu") || has("launch") {
        Some(Action::Start)
    } else if has("open") || has("show") || has("kholo") {
        Some(Action::Open)
    } else {
        None
    }
}

/// Which app a request means: every word of the app's name must appear
/// (so "my tracker" alone is not enough for "expense-tracker" if another
/// app also ends in "tracker"). With one clear match only.
pub fn find<'a>(apps: &'a [App], request: &str) -> Option<&'a App> {
    let text = request.to_lowercase();
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).collect();
    let full: Vec<&App> = apps
        .iter()
        .filter(|a| {
            a.name
                .to_lowercase()
                .split(['-', '_'])
                .all(|w| words.contains(&w))
        })
        .collect();
    if full.len() == 1 {
        return Some(full[0]);
    }
    // Fall back to a unique partial match ("my tracker").
    let partial: Vec<&App> = apps
        .iter()
        .filter(|a| {
            a.name
                .to_lowercase()
                .split(['-', '_'])
                .any(|w| w.len() > 2 && words.contains(&w))
        })
        .collect();
    (full.is_empty() && partial.len() == 1).then(|| partial[0])
}

/// Understands an app request.
pub fn parse_request<'a>(apps: &'a [App], request: &str) -> Option<(&'a App, Action)> {
    let action = action_of(&request.to_lowercase())?;
    Some((find(apps, request)?, action))
}

/// What Friday will do, in one line.
pub fn describe(app: &App, action: Action) -> String {
    match action {
        Action::Open => format!(
            "Opening {} at {} (starting it first if needed).",
            app.name, app.url
        ),
        Action::Start => format!("Starting {}.", app.name),
        Action::Stop => format!("Stopping {}.", app.name),
        Action::Restart => format!("Restarting {}.", app.name),
        Action::Status => format!("Checking whether {} is up at {}.", app.name, app.url),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "# my apps
expense-tracker | http://arch-laptop:8081 | docker compose -f ~/apps/expenses/compose.yaml up -d | docker compose -f ~/apps/expenses/compose.yaml down
coffee-site | http://arch-laptop:8080 | docker compose -f ~/apps/coffee/compose.yaml up -d | docker compose -f ~/apps/coffee/compose.yaml down
habit-tracker | http://arch-laptop:8082 | systemctl --user start habits | systemctl --user stop habits
";

    fn apps() -> Vec<App> {
        let (apps, errors) = parse(LIST);
        assert!(errors.is_empty(), "{errors:?}");
        apps
    }

    #[test]
    fn parses_the_list() {
        let a = apps();
        assert_eq!(a.len(), 3);
        assert_eq!(a[2].start, "systemctl --user start habits");
        let (_, errors) =
            parse("bad line\nx | ftp://y | a | b\nok | http://h | a | b\nok | http://h | a | b");
        assert_eq!(errors.len(), 3, "{errors:?}");
        assert!(errors[2].contains("listed twice"));
    }

    #[test]
    fn matching_table() {
        let a = apps();
        let cases = [
            (
                "open my expense tracker",
                Some(("expense-tracker", Action::Open)),
            ),
            ("stop the coffee site", Some(("coffee-site", Action::Stop))),
            (
                "is my coffee site running?",
                Some(("coffee-site", Action::Status)),
            ),
            (
                "restart the habit tracker",
                Some(("habit-tracker", Action::Restart)),
            ),
            (
                "coffee site chalu karo",
                Some(("coffee-site", Action::Start)),
            ),
            ("open my tracker", None),
            ("open my expenses", None),
            ("open spotify", None),
            ("tell me about coffee", None),
        ];
        for (text, expected) in cases {
            let got = parse_request(&a, text).map(|(app, act)| (app.name.as_str(), act));
            assert_eq!(got, expected, "{text}");
        }
    }

    #[test]
    fn unique_partial_name_is_enough() {
        let (a, _) =
            parse("expense-tracker | http://h:1 | up | down\ncoffee-site | http://h:2 | up | down");
        assert_eq!(
            parse_request(&a, "open my tracker").map(|(x, _)| x.name.as_str()),
            Some("expense-tracker")
        );
    }

    #[test]
    fn descriptions() {
        let a = apps();
        assert_eq!(
            describe(&a[0], Action::Open),
            "Opening expense-tracker at http://arch-laptop:8081 (starting it first if needed)."
        );
        assert_eq!(describe(&a[1], Action::Stop), "Stopping coffee-site.");
    }
}
