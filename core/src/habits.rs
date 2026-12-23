// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Habits: Friday notices requests you repeat and offers to save each one as
//! a single shortcut. Detection only reads your own task history; nothing is
//! saved until you say yes.

use crate::tasks::Task;

/// A request counts as a habit after this many times…
pub const MIN_REPEATS: usize = 3;
/// …within this many days.
pub const WINDOW_DAYS: i64 = 30;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Habit {
    /// The request as you last wrote it.
    pub example: String,
    pub count: usize,
    /// A suggested shortcut name, e.g. "fix-failing-tests".
    pub shortcut: String,
}

/// Lower case, punctuation removed, filler words dropped, spaces collapsed,
/// so "Please fix the failing tests!" and "fix failing tests" match.
pub fn normalize(request: &str) -> String {
    const FILLER: &[&str] = &[
        "please", "pls", "can", "you", "could", "the", "a", "an", "for", "me", "my", "kindly",
        "karo", "kar", "do", "zara",
    ];
    request
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !FILLER.contains(w))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Habits in tasks created within [`WINDOW_DAYS`] before `now`, most frequent first.
pub fn find(tasks: &[Task], now: i64) -> Vec<Habit> {
    let since = now - WINDOW_DAYS * 86_400;
    let mut groups: Vec<(String, Vec<&Task>)> = Vec::new();
    for t in tasks
        .iter()
        .filter(|t| t.created >= since && t.created <= now)
    {
        let key = normalize(&t.request);
        if key.is_empty() {
            continue;
        }
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, list)) => list.push(t),
            None => groups.push((key, vec![t])),
        }
    }
    let mut habits: Vec<Habit> = groups
        .into_iter()
        .filter(|(_, list)| list.len() >= MIN_REPEATS)
        .map(|(key, list)| {
            let latest = list.iter().max_by_key(|t| t.created).expect("not empty");
            Habit {
                example: latest.request.clone(),
                count: list.len(),
                shortcut: shortcut_name(&key),
            }
        })
        .collect();
    habits.sort_by(|a, b| b.count.cmp(&a.count).then(a.shortcut.cmp(&b.shortcut)));
    habits
}

/// The first four words of the normalized request, joined with dashes.
fn shortcut_name(key: &str) -> String {
    key.split(' ').take(4).collect::<Vec<_>>().join("-")
}

/// Up to two shortcut offers, one per line, for the summary and briefing.
pub fn offers_text(tasks: &[Task], now: i64) -> String {
    find(tasks, now)
        .iter()
        .take(2)
        .map(|h| format!("Shortcut idea: {}\n", offer(h)))
        .collect()
}

/// The offer shown to you (in the daily summary or the app).
pub fn offer(h: &Habit) -> String {
    format!(
        "You asked \"{}\" {} times this month. Save it as the shortcut \"{}\"?",
        h.example, h.count, h.shortcut
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::State;

    const NOW: i64 = 1_797_120_000;
    const DAY: i64 = 86_400;

    fn task(id: i64, request: &str, created: i64) -> Task {
        Task {
            id,
            request: request.into(),
            state: State::Done,
            agent: None,
            created,
            updated: created,
            result: None,
        }
    }

    #[test]
    fn normalizing_matches_small_differences() {
        assert_eq!(
            normalize("Please fix the failing tests!"),
            "fix failing tests"
        );
        assert_eq!(normalize("fix failing tests"), "fix failing tests");
        assert_eq!(normalize("Can you deploy my site?"), "deploy site");
        assert_eq!(normalize("tests chala do zara"), "tests chala");
        assert_eq!(normalize("?!"), "");
    }

    #[test]
    fn finds_repeats_in_the_last_30_days() {
        let tasks = vec![
            task(1, "fix the failing tests", NOW - 20 * DAY),
            task(2, "Please fix failing tests", NOW - 10 * DAY),
            task(3, "fix failing tests!", NOW - DAY),
            task(4, "deploy my site", NOW - 40 * DAY),
            task(5, "deploy my site", NOW - 2 * DAY),
            task(6, "deploy the site", NOW - DAY),
            task(7, "summarise today's commits", NOW - DAY),
            task(8, "summarise today's commits", NOW - DAY),
        ];
        let habits = find(&tasks, NOW);
        assert_eq!(habits.len(), 1, "{habits:?}");
        assert_eq!(habits[0].count, 3);
        assert_eq!(habits[0].example, "fix failing tests!");
        assert_eq!(habits[0].shortcut, "fix-failing-tests");
        assert_eq!(
            offer(&habits[0]),
            "You asked \"fix failing tests!\" 3 times this month. Save it as the shortcut \"fix-failing-tests\"?"
        );
    }

    #[test]
    fn offers_text_shows_at_most_two() {
        let mut tasks = Vec::new();
        for (n, req) in ["check limits", "fix failing tests", "deploy site"]
            .iter()
            .enumerate()
        {
            for i in 0..3 {
                tasks.push(task((n * 10 + i) as i64, req, NOW - i as i64));
            }
        }
        let text = offers_text(&tasks, NOW);
        assert_eq!(text.lines().count(), 2);
        assert!(text.starts_with("Shortcut idea: You asked"));
        assert_eq!(offers_text(&[], NOW), "");
    }

    #[test]
    fn most_frequent_first_and_short_names() {
        let mut tasks = Vec::new();
        for i in 0..4 {
            tasks.push(task(
                i,
                "run the weekly backup of photos to the arch laptop",
                NOW - i,
            ));
        }
        for i in 10..13 {
            tasks.push(task(i, "check limits", NOW - i));
        }
        let habits = find(&tasks, NOW);
        assert_eq!(habits[0].shortcut, "run-weekly-backup-of");
        assert_eq!(habits[1].shortcut, "check-limits");
        assert!(find(&[], NOW).is_empty());
    }
}
