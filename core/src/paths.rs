// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! `fridayd paths`: where every Friday file lives and whether it exists, so
//! you can find, back up or delete them. Secret values are never in these
//! files (they live in the system keychain).

use std::path::{Path, PathBuf};

/// (what it is, where it is) for every file and folder Friday keeps.
pub fn all(home: &Path) -> Vec<(&'static str, PathBuf)> {
    vec![
        ("Task store", crate::tasks::default_db_path()),
        (
            "Task folders",
            crate::runner::task_dir(home, 0)
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default(),
        ),
        ("Audit log", crate::audit::default_dir()),
        (
            "Vault names (no values)",
            crate::vault::default_names_file(),
        ),
        ("API token", crate::api::default_token_file()),
        ("Friday server address", crate::remote::default_file()),
        ("Reply language", crate::language::default_file()),
        ("Study mode / focus", crate::study::default_flag()),
        ("Monthly budget", crate::spending::default_budget_file()),
        ("Your apps", crate::apps::default_file()),
        (
            "App command logs",
            crate::app_control::default_apps_dir(home),
        ),
        ("Exams (study plan)", crate::planner::default_file()),
        ("Shortcuts", crate::shortcuts::default_file()),
        (
            "Watch folders: seen files",
            crate::watch::default_seen_file(),
        ),
        ("Playbooks", crate::forge::default_dir()),
        ("System prompt", crate::brain::default_prompt_path()),
        ("Eval phrases", crate::eval::default_path()),
    ]
}

pub fn render(items: &[(&str, PathBuf)]) -> String {
    let mut out = String::new();
    for (what, path) in items {
        let mark = if path.exists() { "yes" } else { " - " };
        out.push_str(&format!("{mark}  {what:<26} {}\n", path.display()));
    }
    out.push_str("Secrets themselves are in the system keychain, never in these files.\n");
    out
}

/// Bytes used by a file, or by everything inside a folder. Links are not
/// followed, and what cannot be read counts as nothing.
pub fn size(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    std::fs::read_dir(path)
        .map(|dir| dir.flatten().map(|e| size(&e.path())).sum())
        .unwrap_or(0)
}

/// "0 B", "1.5 KB", "20.0 MB": 1 KB is 1000 bytes, as in Finder.
pub fn human(bytes: u64) -> String {
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let mut n = bytes as f64;
    let mut unit = "B";
    for next in ["KB", "MB", "GB", "TB"] {
        // 999.95 would print as 1000.0, so it already moves to the next unit.
        if n < 999.95 {
            break;
        }
        n /= 1000.0;
        unit = next;
    }
    format!("{n:.1} {unit}")
}

/// `fridayd paths --size`: what Friday keeps, biggest first, with a total.
pub fn render_sizes(items: &[(&str, PathBuf)]) -> String {
    let mut rows: Vec<(u64, &str, &PathBuf)> = items
        .iter()
        .filter(|(_, path)| path.exists())
        .map(|(what, path)| (size(path), *what, path))
        .collect();
    rows.sort_by_key(|(bytes, _, _)| std::cmp::Reverse(*bytes));
    let total = rows.iter().map(|(bytes, _, _)| bytes).sum();
    let mut out = String::new();
    for (bytes, what, path) in rows {
        out.push_str(&format!(
            "{:>9}  {what:<26} {}\n",
            human(bytes),
            path.display()
        ));
    }
    out.push_str(&format!("{:>9}  Total\n", human(total)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_every_file_once_and_marks_what_exists() {
        let home = Path::new("/home/me");
        let items = all(home);
        let mut paths: Vec<&PathBuf> = items.iter().map(|(_, p)| p).collect();
        paths.sort();
        paths.dedup();
        assert_eq!(paths.len(), items.len(), "no two entries share a path");
        let folders = items.iter().find(|(w, _)| *w == "Task folders").unwrap();
        assert_eq!(folders.1, PathBuf::from("/home/me/Friday/tasks"));
        let text = render(&items);
        assert!(text.contains("yes  Playbooks"), "{text}");
        assert!(text.ends_with("never in these files.\n"));
        let fake = render(&[("Nothing", PathBuf::from("/nonexistent/x"))]);
        assert!(fake.starts_with(" -   Nothing"));
    }

    #[test]
    fn sizes_are_readable() {
        for (bytes, text) in [
            (0, "0 B"),
            (999, "999 B"),
            (1_500, "1.5 KB"),
            (999_949, "999.9 KB"),
            (999_999, "1.0 MB"),
            (20_000_000, "20.0 MB"),
            (3_200_000_000, "3.2 GB"),
        ] {
            assert_eq!(human(bytes), text);
        }
    }

    #[test]
    fn sizes_add_up_biggest_first() {
        let dir = std::env::temp_dir().join(format!("friday-paths-size-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("tasks/1")).unwrap();
        std::fs::write(dir.join("small"), [0; 10]).unwrap();
        std::fs::write(dir.join("tasks/a"), [0; 1_000]).unwrap();
        std::fs::write(dir.join("tasks/1/b"), [0; 500]).unwrap();
        // A link back to the folder must not be followed.
        #[cfg(unix)]
        std::os::unix::fs::symlink(&dir, dir.join("tasks/loop")).unwrap();
        let tasks = size(&dir.join("tasks"));
        assert!((1_500..3_000).contains(&tasks), "{tasks}");
        let text = render_sizes(&[
            ("Small", dir.join("small")),
            ("Tasks", dir.join("tasks")),
            ("Missing", dir.join("nope")),
        ]);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3, "{text}");
        assert!(lines[0].contains("Tasks") && lines[1].contains("10 B  Small"));
        assert!(lines[2].ends_with("Total"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
