// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Antigravity driver (T42). Antigravity is app-only on macOS: Friday cannot
//! send it a prompt. When you explicitly pick it, Friday prepares the brief,
//! puts it on the clipboard, opens the app on the project folder and tells
//! you to paste. No synthetic keystrokes, no Accessibility, no System Events.
//!
//! Opening goes through [`CommandRunner`], so tests use a fake and never open
//! an app or touch the clipboard. If an official command-line launcher exists
//! (`agy` or `antigravity` on the PATH, or inside the app bundle) it is used;
//! otherwise `open -a`. On the install checked when this was written, the app
//! bundle held no launcher, so `open -a` is the expected path.

use crate::agents::Environment;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Launcher names looked for, in order.
const CLI_NAMES: [&str; 2] = ["agy", "antigravity"];

/// Runs a program, optionally feeding it stdin. The only place that touches
/// the real system.
pub trait CommandRunner {
    fn run(&self, program: &str, args: &[String], stdin: Option<&str>) -> Result<(), String>;
}

pub struct SystemRunner;

impl CommandRunner for SystemRunner {
    fn run(&self, program: &str, args: &[String], stdin: Option<&str>) -> Result<(), String> {
        let mut child = Command::new(program)
            .args(args)
            // launchd sets no locale, and pbcopy then garbles anything but ASCII.
            .env("LC_CTYPE", "UTF-8")
            .stdin(if stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot run {program}: {e}"))?;
        if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
            pipe.write_all(text.as_bytes())
                .map_err(|e| format!("{program}: {e}"))?;
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("{program} failed ({status})"))
        }
    }
}

/// How the app gets opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launcher {
    /// An official command-line launcher: `<cli> <folder>`.
    Cli(PathBuf),
    /// `open -a <app> <folder>`.
    App(PathBuf),
}

/// Looks (read-only, nothing is launched) for a launcher, else the app.
pub fn find_launcher(env: &Environment) -> Option<Launcher> {
    let mut apps = Vec::new();
    for dir in &env.app_dirs {
        let app = dir.join("Antigravity.app");
        if app.is_dir() {
            apps.push(app);
        }
    }
    let in_bundle = apps.iter().flat_map(|app| {
        CLI_NAMES.iter().flat_map(move |n| {
            [
                app.join("Contents/Resources/app/bin").join(n),
                app.join("Contents/Resources/bin").join(n),
            ]
        })
    });
    let on_path = env
        .bin_dirs
        .iter()
        .flat_map(|d| CLI_NAMES.iter().map(move |n| d.join(n)));
    on_path
        .chain(in_bundle)
        .find(|p| is_executable(p))
        .map(Launcher::Cli)
        .or_else(|| apps.into_iter().next().map(Launcher::App))
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// Clipboard, then open. Returns what to tell the user. Nothing happens if
/// the app is not installed or the folder does not exist.
pub fn hand_off(
    runner: &dyn CommandRunner,
    launcher: Option<&Launcher>,
    project: &Path,
    brief: &str,
    secrets: &[String],
) -> Result<String, String> {
    let launcher = launcher.ok_or("Antigravity is not installed")?;
    if !project.is_dir() {
        return Err(format!("{} is not a folder", project.display()));
    }
    let brief = crate::redact::redact(brief, secrets);
    let folder = project.to_string_lossy().into_owned();
    runner
        .run("pbcopy", &[], Some(&brief))
        .map_err(|e| format!("could not copy the brief: {e}"))?;
    let opened = match launcher {
        Launcher::Cli(cli) => {
            runner.run(&cli.to_string_lossy(), std::slice::from_ref(&folder), None)
        }
        Launcher::App(app) => runner.run(
            "open",
            &[
                "-a".into(),
                app.to_string_lossy().into_owned(),
                folder.clone(),
            ],
            None,
        ),
    };
    opened.map_err(|e| {
        format!("The brief is on your clipboard, but Antigravity did not open: {e}")
    })?;
    Ok(format!(
        "The brief is on your clipboard and Antigravity is opening {folder}.\n\
         Click in its agent panel, press Cmd+V, read it, then press Enter yourself.\n\
         Friday does not type for you.\n"
    ))
}

/// `fridayd antigravity "<request>" [project]`: forge the brief (with project
/// memory), then hand it off. Only runs because you asked for Antigravity.
pub fn cli_from_system(args: &[String]) -> Result<String, String> {
    let request = args
        .first()
        .ok_or("usage: fridayd antigravity \"<request>\" [project]")?;
    let project = match args.get(1) {
        Some(p) => PathBuf::from(p),
        None => std::env::current_dir().map_err(|e| e.to_string())?,
    };
    let (books, _) = crate::forge::load_dir(&crate::forge::default_dir());
    let mut brief = match crate::forge::find(&books, request) {
        Some(book) => crate::forge::forge(book, request).prompt,
        None => format!("Request: {}", request.trim()),
    };
    brief = crate::knowledge::with_notes(&brief, &crate::knowledge::default_dir(), request);
    let notes = crate::memory::section_for(&crate::memory::default_dir(), &project);
    if !notes.is_empty() {
        brief = format!("{}\n\n{}", brief.trim_end(), notes.trim_end());
    }
    let secrets = crate::vault::Vault::new(
        crate::vault::KeychainStore,
        crate::vault::default_names_file(),
    )
    .values();
    let launcher = find_launcher(&Environment::from_system());
    hand_off(&SystemRunner, launcher.as_ref(), &project, &brief, &secrets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    type Call = (String, Vec<String>, Option<String>);

    #[derive(Default)]
    struct Fake {
        calls: RefCell<Vec<Call>>,
        fail_open: bool,
    }

    impl CommandRunner for Fake {
        fn run(&self, program: &str, args: &[String], stdin: Option<&str>) -> Result<(), String> {
            self.calls
                .borrow_mut()
                .push((program.into(), args.to_vec(), stdin.map(String::from)));
            if self.fail_open && program != "pbcopy" {
                return Err("boom".into());
            }
            Ok(())
        }
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("friday-ag-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn copies_then_opens_the_app_on_the_folder() {
        let d = tmp("app");
        let fake = Fake::default();
        let app = Launcher::App(PathBuf::from("/Applications/Antigravity.app"));
        let msg = hand_off(
            &fake,
            Some(&app),
            &d,
            "build a site sk-abcdefghijklmnopqrstuv1234",
            &[],
        )
        .unwrap();
        let calls = fake.calls.borrow();
        assert_eq!(calls[0].0, "pbcopy");
        assert_eq!(calls[0].2.as_deref(), Some("build a site [secret]"));
        assert_eq!(calls[1].0, "open");
        assert_eq!(calls[1].1[..2], ["-a", "/Applications/Antigravity.app"]);
        assert!(msg.contains("Cmd+V") && msg.contains("Enter yourself"));
        assert_eq!(calls.len(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn prefers_the_official_launcher() {
        let d = tmp("cli");
        let bin = d.join("bin");
        let apps = d.join("Applications");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(apps.join("Antigravity.app")).unwrap();
        let env = Environment {
            bin_dirs: vec![bin.clone()],
            app_dirs: vec![apps.clone()],
        };
        assert_eq!(
            find_launcher(&env),
            Some(Launcher::App(apps.join("Antigravity.app")))
        );
        let cli = bin.join("agy");
        std::fs::write(&cli, "#!/bin/sh\n").unwrap();
        // Not executable yet: still the app.
        assert!(matches!(find_launcher(&env), Some(Launcher::App(_))));
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(find_launcher(&env), Some(Launcher::Cli(cli.clone())));
        let fake = Fake::default();
        hand_off(&fake, find_launcher(&env).as_ref(), &d, "x", &[]).unwrap();
        assert_eq!(fake.calls.borrow()[1].0, cli.to_string_lossy());
        assert_eq!(
            fake.calls.borrow()[1].1,
            vec![d.to_string_lossy().to_string()]
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn not_installed_or_bad_folder_touches_nothing() {
        let d = tmp("none");
        let fake = Fake::default();
        assert!(hand_off(&fake, None, &d, "x", &[]).is_err());
        let app = Launcher::App(PathBuf::from("/x/Antigravity.app"));
        assert!(hand_off(&fake, Some(&app), &d.join("missing"), "x", &[]).is_err());
        assert!(fake.calls.borrow().is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn open_failure_says_the_clipboard_was_set() {
        let d = tmp("fail");
        let fake = Fake {
            fail_open: true,
            ..Default::default()
        };
        let app = Launcher::App(PathBuf::from("/x/Antigravity.app"));
        let e = hand_off(&fake, Some(&app), &d, "x", &[]).unwrap_err();
        assert!(e.contains("clipboard"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
