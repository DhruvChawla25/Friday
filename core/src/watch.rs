// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Watch folders: drop a file into a folder and Friday acts. Each rule names
//! a folder, the file extensions it cares about, and the request to make for
//! a new file. Friday remembers which files it has already seen, so each
//! file is handled once. Requests still go through routing, privacy and
//! approval gates like any other task (an install always asks you first).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub folder: PathBuf,
    /// Lower-case extensions without the dot, e.g. `["dmg"]`.
    pub extensions: Vec<String>,
    /// The request to make; `{file}` is replaced by the file's full path.
    pub request: String,
}

/// The starting rules (design §11): a DMG in Downloads → install it, a PDF
/// in `~/Friday/Inbox` → a private summary.
pub fn default_rules(home: &Path) -> Vec<Rule> {
    vec![
        Rule {
            folder: home.join("Downloads"),
            extensions: vec!["dmg".into()],
            request: "install the app from {file}".into(),
        },
        Rule {
            folder: home.join("Friday/Inbox"),
            extensions: vec!["pdf".into()],
            request: "summarise this private document: {file}".into(),
        },
    ]
}

/// A file that matched a rule, and the task request to make for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub file: PathBuf,
    pub request: String,
}

/// Files already handled, kept as one path per line.
pub struct Seen {
    file: PathBuf,
    paths: BTreeSet<String>,
}

impl Seen {
    pub fn load(file: PathBuf) -> Seen {
        let paths = std::fs::read_to_string(&file)
            .unwrap_or_default()
            .lines()
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();
        Seen { file, paths }
    }

    pub fn save(&self) -> std::io::Result<()> {
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut text: String = self.paths.iter().map(|p| format!("{p}\n")).collect();
        if text.is_empty() {
            text.push('\n');
        }
        std::fs::write(&self.file, text)
    }
}

/// `watch-seen.txt` next to the task database.
pub fn default_seen_file() -> PathBuf {
    crate::tasks::default_db_path().with_file_name("watch-seen.txt")
}

/// New matching files since the last look. Hidden files and files still
/// being downloaded (`.crdownload`, `.part`, `.download`) are skipped.
/// The first look at a folder only records what is already there, so old
/// files never trigger tasks.
pub fn scan(rules: &[Rule], seen: &mut Seen) -> Vec<Hit> {
    let mut hits = Vec::new();
    for rule in rules {
        let marker = format!("folder:{}", rule.folder.display());
        let first_look = !seen.paths.contains(&marker);
        let Ok(entries) = std::fs::read_dir(&rule.folder) else {
            continue;
        };
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect();
        files.sort();
        for path in files {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if name.starts_with('.') {
                continue;
            }
            let ext = path
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if ["crdownload", "part", "download"].contains(&ext.as_str())
                || !rule.extensions.contains(&ext)
            {
                continue;
            }
            let key = path.display().to_string();
            if seen.paths.insert(key.clone()) && !first_look {
                hits.push(Hit {
                    request: rule.request.replace("{file}", &key),
                    file: path,
                });
            }
        }
        seen.paths.insert(marker);
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("friday-watch-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn new_files_only_and_once() {
        let home = temp("new");
        let downloads = home.join("Downloads");
        std::fs::create_dir_all(&downloads).unwrap();
        std::fs::write(downloads.join("old.dmg"), "x").unwrap();
        let rules = default_rules(&home);
        let seen_file = home.join("state/watch-seen.txt");

        let mut seen = Seen::load(seen_file.clone());
        assert!(
            scan(&rules, &mut seen).is_empty(),
            "first look only records"
        );
        seen.save().unwrap();

        std::fs::write(downloads.join("Zoom.DMG"), "x").unwrap();
        std::fs::write(downloads.join("notes.txt"), "x").unwrap();
        std::fs::write(downloads.join("big.dmg.crdownload"), "x").unwrap();
        std::fs::write(downloads.join(".hidden.dmg"), "x").unwrap();
        let mut seen = Seen::load(seen_file.clone());
        let hits = scan(&rules, &mut seen);
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(
            hits[0].request,
            format!(
                "install the app from {}",
                downloads.join("Zoom.DMG").display()
            )
        );
        seen.save().unwrap();

        let mut seen = Seen::load(seen_file);
        assert!(scan(&rules, &mut seen).is_empty(), "handled once");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn pdf_in_inbox_becomes_a_private_summary() {
        let home = temp("pdf");
        let inbox = home.join("Friday/Inbox");
        std::fs::create_dir_all(&inbox).unwrap();
        let mut seen = Seen::load(home.join("seen.txt"));
        scan(&default_rules(&home), &mut seen);
        std::fs::write(inbox.join("report.pdf"), "x").unwrap();
        let hits = scan(&default_rules(&home), &mut seen);
        assert_eq!(hits.len(), 1);
        let request = &hits[0].request;
        assert!(request.starts_with("summarise this private document:"));
        // The request is classified as private, so only a local AI may run it.
        assert!(crate::pipeline::classify(request).private);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn install_requests_hit_the_approval_gate() {
        let dir = Path::new("/home/me/Friday/tasks/1");
        let actions = crate::approvals::classify_command("brew install --cask ./Zoom.dmg", dir);
        assert_eq!(actions.first().map(|a| a.kind()), Some("install"));
    }

    #[test]
    fn missing_folders_are_fine() {
        let mut seen = Seen::load(PathBuf::from("/nonexistent/seen.txt"));
        assert!(scan(&default_rules(Path::new("/nonexistent")), &mut seen).is_empty());
    }
}
