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
}
