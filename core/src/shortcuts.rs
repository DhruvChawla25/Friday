// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Shortcuts: a short name for a request you make often (the habits offer,
//! T48). `fridayd shortcut add fix-tests "fix the failing tests"`, then
//! `fridayd do fix-tests`. Kept in `shortcuts.txt`, one `name | request` per line.

use std::path::{Path, PathBuf};

/// `shortcuts.txt` next to the task database.
pub fn default_file() -> PathBuf {
    crate::tasks::default_db_path().with_file_name("shortcuts.txt")
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 40
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn check_name(name: &str) -> Result<(), String> {
    if valid_name(name) {
        return Ok(());
    }
    Err(format!(
        "\"{name}\" is not a valid name (letters, digits, - and _, up to 40)"
    ))
}

/// All shortcuts, in file order.
pub fn load(file: &Path) -> Vec<(String, String)> {
    std::fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let (n, r) = l.split_once('|')?;
            let (n, r) = (n.trim(), r.trim());
            (valid_name(n) && !r.is_empty()).then(|| (n.to_string(), r.to_string()))
        })
        .collect()
}

fn save(file: &Path, all: &[(String, String)]) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text: String = all.iter().map(|(n, r)| format!("{n} | {r}\n")).collect();
    std::fs::write(file, text).map_err(|e| e.to_string())
}

/// The request a shortcut stands for.
pub fn get(file: &Path, name: &str) -> Option<String> {
    load(file)
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, r)| r)
}

/// `fridayd shortcut add|list|rename|remove`.
pub fn run_cli(file: &Path, args: &[String]) -> Result<String, String> {
    let usage = "USAGE:\n  fridayd shortcut add <name> \"<request>\"\n  fridayd shortcut list\n  fridayd shortcut rename <name> <new name>\n  fridayd shortcut remove <name>\n  fridayd do <name>\n";
    match args.first().map(String::as_str) {
        Some("add") => {
            let name = args.get(1).ok_or(usage)?;
            let request = args[2..].join(" ");
            let request = request.trim();
            check_name(name)?;
            if request.is_empty() || request.contains('\n') {
                return Err(usage.into());
            }
            let mut all = load(file);
            if all.iter().any(|(n, _)| n == name) {
                return Err(format!("\"{name}\" already exists; remove it first"));
            }
            all.push((name.clone(), request.replace('|', "/")));
            save(file, &all)?;
            Ok(format!("Saved. Run it with: fridayd do {name}\n"))
        }
        // One name per line and nothing else, for tab completion.
        Some("names") => Ok(load(file).iter().map(|(n, _)| format!("{n}\n")).collect()),
        Some("list") | None => {
            let all = load(file);
            if all.is_empty() {
                return Ok(
                    "No shortcuts yet. Add one: fridayd shortcut add <name> \"<request>\"\n".into(),
                );
            }
            Ok(all.iter().map(|(n, r)| format!("{n:<20} {r}\n")).collect())
        }
        Some("rename") => {
            let (old, new) = (args.get(1).ok_or(usage)?, args.get(2).ok_or(usage)?);
            check_name(new)?;
            let mut all = load(file);
            let at = all
                .iter()
                .position(|(n, _)| n == old)
                .ok_or_else(|| format!("no shortcut called \"{old}\""))?;
            if all.iter().any(|(n, _)| n == new) {
                return Err(format!("\"{new}\" already exists; remove it first"));
            }
            all[at].0 = new.clone();
            save(file, &all)?;
            Ok(format!("Renamed. Run it with: fridayd do {new}\n"))
        }
        Some("remove") => {
            let name = args.get(1).ok_or(usage)?;
            let mut all = load(file);
            let before = all.len();
            all.retain(|(n, _)| n != name);
            if all.len() == before {
                return Err(format!("no shortcut called \"{name}\""));
            }
            save(file, &all)?;
            Ok(format!("Removed {name}.\n"))
        }
        _ => Err(usage.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn add_list_get_remove() {
        let file = std::env::temp_dir()
            .join(format!("friday-shortcuts-{}", std::process::id()))
            .join("shortcuts.txt");
        let _ = std::fs::remove_file(&file);
        assert!(run_cli(&file, &[]).unwrap().starts_with("No shortcuts yet"));
        assert_eq!(
            run_cli(
                &file,
                &args(&["add", "fix-tests", "fix", "the", "failing", "tests"])
            )
            .unwrap(),
            "Saved. Run it with: fridayd do fix-tests\n"
        );
        run_cli(&file, &args(&["add", "limits", "check my limits | now"])).unwrap();
        assert_eq!(
            get(&file, "fix-tests").as_deref(),
            Some("fix the failing tests")
        );
        assert_eq!(
            get(&file, "limits").as_deref(),
            Some("check my limits / now"),
            "| is not allowed inside"
        );
        assert!(
            run_cli(&file, &args(&["list"]))
                .unwrap()
                .contains("fix-tests            fix the failing tests\n")
        );
        assert!(
            run_cli(&file, &args(&["add", "fix-tests", "x"]))
                .unwrap_err()
                .contains("already exists")
        );
        assert!(run_cli(&file, &args(&["add", "bad name", "x"])).is_err());
        assert!(run_cli(&file, &args(&["add", "empty"])).is_err());
        run_cli(&file, &args(&["remove", "fix-tests"])).unwrap();
        assert_eq!(get(&file, "fix-tests"), None);
        assert!(run_cli(&file, &args(&["remove", "fix-tests"])).is_err());
    }

    #[test]
    fn rename_keeps_the_request_and_the_order() {
        let file = std::env::temp_dir()
            .join(format!("friday-shortcut-rename-{}", std::process::id()))
            .join("shortcuts.txt");
        let _ = std::fs::remove_file(&file);
        assert_eq!(run_cli(&file, &args(&["names"])).unwrap(), "");
        run_cli(&file, &args(&["add", "a", "first"])).unwrap();
        run_cli(&file, &args(&["add", "b", "second"])).unwrap();
        run_cli(&file, &args(&["rename", "a", "c"])).unwrap();
        assert_eq!(run_cli(&file, &args(&["names"])).unwrap(), "c\nb\n");
        let pair = |n: &str, r: &str| (n.to_string(), r.to_string());
        assert_eq!(load(&file), vec![pair("c", "first"), pair("b", "second")]);
        for bad in [
            ["rename", "a", "d"],
            ["rename", "c", "b"],
            ["rename", "c", "x y"],
        ] {
            assert!(run_cli(&file, &args(&bad)).is_err(), "{bad:?}");
        }
        assert!(run_cli(&file, &args(&["rename", "c"])).is_err());
        let missing = run_cli(&file, &args(&["rename", "a", "b"])).unwrap_err();
        assert_eq!(missing, "no shortcut called \"a\"", "even when b is taken");
        assert_eq!(load(&file).len(), 2, "a refused rename changes nothing");
    }
}
