// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! "give me updates on the Weather Station project": finds the folder in
//! `~/Projects` and says where the work stands, from its Git history and the
//! status heading of its README, STATUS, TODO or TASKS file.
//!
//! Read-only. A project may hold somebody else's code, so nothing its own Git
//! configuration names is run, links are not followed, and text found in its
//! files is only shown. Only the app's own skill sends this action, on your
//! words: it is not in `ai/skills.json`, so the local model cannot choose it.

use crate::{courses, limits, notes, redact};
use serde_json::Value;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant, UNIX_EPOCH};

/// The name of this action on the app's link.
pub const SKILL: &str = "project_status";

/// For everything together; the app is waiting for the reply.
const LIMIT: Duration = Duration::from_secs(8);
const MAX_OUTPUT: u64 = 4 << 20;
const MAX_FILE: u64 = 256 << 10;
const MAX_ENTRIES: usize = 20_000;
const LINE: usize = 100;

pub fn perform(args: &Value) -> Result<String, String> {
    let home = std::env::var_os("HOME").ok_or("I cannot find your home folder.")?;
    report(args, &Path::new(&home).join("Projects"), limits::now())
}

/// `args`: `project`, the name as you said it. `now` is in Unix seconds.
pub fn report(args: &Value, projects: &Path, now: i64) -> Result<String, String> {
    let said = args["project"].as_str().unwrap_or_default();
    let said = clip(&plain(said), 60);
    if key(&said).is_empty() {
        return Err("Which project?".into());
    }
    let root = fs::canonicalize(projects).map_err(|_| "I cannot find your ~/Projects folder.")?;
    let name = find(&said, folders(&root))?;
    let dir = root.join(&name);
    let deadline = Instant::now() + LIMIT;

    let title = plain(&name.replace('_', " "));
    let mut lines = match Git::open(&root, &dir, deadline) {
        Some(git) => history(&git, &title, now),
        None => vec![undated(&dir, &title, now, deadline)],
    };
    lines.extend(written_status(&dir));
    Ok(lines.join("\n"))
}

// Finding the folder

/// The folders directly in `root`. Links and hidden folders do not count.
fn folders(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// Letters and digits only: "Sun rise lamp project" and "Sunrise_Lamp" match.
fn key(name: &str) -> String {
    let all: String = name
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    match all.strip_suffix("project") {
        Some(rest) if !rest.is_empty() => rest.into(),
        _ => all,
    }
}

/// The whole name, or else part of one that starts at one of its words.
fn find(said: &str, names: Vec<String>) -> Result<String, String> {
    let wanted = key(said);
    let mut found: Vec<&String> = names.iter().filter(|n| key(n) == wanted).collect();
    if found.is_empty() && wanted.chars().count() >= 3 {
        found = names.iter().filter(|n| has_words(n, &wanted)).collect();
    }
    match found.as_slice() {
        [] => Err(format!(
            "I found no project called {said} in your Projects folder."
        )),
        [one] => Ok(one.to_string()),
        many => {
            let shown: Vec<String> = many.iter().take(5).map(|n| plain(n)).collect();
            let more = match many.len() - shown.len() {
                0 => String::new(),
                n => format!(", and {n} more"),
            };
            Err(format!(
                "{} projects match {said}: {}{more}. Ask again with the full name.",
                many.len(),
                shown.join(", ")
            ))
        }
    }
}

fn has_words(name: &str, wanted: &str) -> bool {
    let chars: Vec<char> = name.chars().collect();
    (0..chars.len()).any(|i| {
        let starts = chars[i].is_alphanumeric()
            && (i == 0
                || !chars[i - 1].is_alphanumeric()
                || chars[i].is_uppercase()
                    && (chars[i - 1].is_lowercase()
                        || chars.get(i + 1).is_some_and(|c| c.is_lowercase())));
        starts && key(&chars[i..].iter().collect::<String>()).starts_with(wanted)
    })
}

// Git

struct Git<'a> {
    dir: &'a Path,
    root: &'a Path,
    deadline: Instant,
    /// Settings that win over the project's own.
    config: Vec<(String, &'static str)>,
}

impl<'a> Git<'a> {
    /// `None`: no Git history of its own, or one kept outside `root`.
    fn open(root: &'a Path, dir: &'a Path, deadline: Instant) -> Option<Self> {
        fs::symlink_metadata(dir.join(".git")).ok()?;
        let mut git = Git {
            dir,
            root,
            deadline,
            config: vec![
                ("core.fsmonitor".into(), "false"),
                ("core.hooksPath".into(), "/dev/null"),
            ],
        };
        let places = git.text(&[
            "rev-parse",
            "--path-format=absolute",
            "--show-toplevel",
            "--git-dir",
            "--git-common-dir",
        ])?;
        let places: Vec<PathBuf> = places
            .lines()
            .map(fs::canonicalize)
            .collect::<Result<_, _>>()
            .ok()?;
        let inside = places.len() == 3 && places[0] == dir;
        if !inside || !places.iter().all(|p| p.starts_with(root)) {
            return None;
        }
        // `git status` would run these programs on changed files.
        let (code, filters) = git.run(&["config", "--null", "--name-only", "--list"])?;
        if code != 0 {
            return None;
        }
        for name in String::from_utf8(filters).ok()?.split('\0') {
            if !name.starts_with("filter.") {
                continue;
            }
            let off = if name.ends_with(".required") {
                "false"
            } else {
                ""
            };
            git.config.push((name.into(), off));
        }
        Some(git)
    }

    fn text(&self, args: &[&str]) -> Option<String> {
        let (code, out) = self.run(args)?;
        (code == 0).then(|| String::from_utf8_lossy(&out).into_owned())
    }

    /// The exit code and output. `None`: too slow, or far too much output.
    fn run(&self, args: &[&str]) -> Option<(i32, Vec<u8>)> {
        let mut command = Command::new("/usr/bin/git");
        command
            .args(["--no-pager", "--no-optional-locks", "-C"])
            .arg(self.dir)
            .args(args)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", std::env::var_os("HOME").unwrap_or_default())
            // Never a repository in a folder above, never the network.
            .env("GIT_CEILING_DIRECTORIES", self.root)
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_CONFIG_COUNT", self.config.len().to_string());
        for (i, (name, value)) in self.config.iter().enumerate() {
            command
                .env(format!("GIT_CONFIG_KEY_{i}"), name)
                .env(format!("GIT_CONFIG_VALUE_{i}"), value);
        }
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let pipe = child.stdout.take()?;
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            let mut out = Vec::new();
            let read = pipe.take(MAX_OUTPUT).read_to_end(&mut out);
            let _ = send.send(read.is_ok().then_some(out));
        });
        let left = self.deadline.saturating_duration_since(Instant::now());
        let out = receive.recv_timeout(left).ok().flatten();
        let out = out.filter(|o| (o.len() as u64) < MAX_OUTPUT);
        if out.is_none() {
            let _ = child.kill();
        }
        let status = child.wait().ok()?;
        Some((status.code()?, out?))
    }
}

fn history(git: &Git, title: &str, now: i64) -> Vec<String> {
    let log = git.text(&[
        "log",
        "-3",
        "--no-show-signature",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--encoding=UTF-8",
        "--format=%ct%x09%s",
    ]);
    let commits: Vec<(i64, String)> = log
        .iter()
        .flat_map(|l| l.lines())
        .filter_map(|l| l.split_once('\t'))
        .filter_map(|(at, subject)| Some((at.parse().ok()?, shown(subject))))
        .collect();
    let mut first = match commits.first() {
        Some((at, _)) => format!("{title}: last commit {}", day(*at, now)),
        None => format!("{title}: I could read no commits"),
    };
    match git.text(&["branch", "--show-current"]) {
        Some(b) if !b.trim().is_empty() => first += &format!(", on branch {}", shown(&b)),
        Some(_) => first += ", not on a branch",
        None => {}
    }
    first += &match uncommitted(git) {
        Some(0) => ". Everything is committed.".into(),
        Some(1) => ". 1 file is not committed.".into(),
        Some(n) => format!(". {n} files are not committed."),
        None => ". I could not count the uncommitted files.".into(),
    };
    let mut lines = vec![first];
    if !commits.is_empty() {
        let one = commits.len() == 1;
        lines.push(
            if one {
                "Latest commit:"
            } else {
                "Latest commits:"
            }
            .into(),
        );
        lines.extend(commits.into_iter().map(|(_, s)| format!("• {s}")));
    }
    lines
}

fn uncommitted(git: &Git) -> Option<usize> {
    let (code, out) = git.run(&[
        "status",
        "--porcelain",
        "-z",
        "--no-renames",
        "--untracked-files=all",
        // Their own configuration would count there.
        "--ignore-submodules=all",
    ])?;
    (code == 0).then(|| out.iter().filter(|b| **b == 0).count())
}

// A folder without Git

fn undated(dir: &Path, title: &str, now: i64, deadline: Instant) -> String {
    let (latest, all) = last_change(dir, deadline);
    match latest {
        Some(at) => format!(
            "{title}: files last changed {}{}. I found no Git history to read.",
            day(at, now),
            if all { "" } else { ", in the part I checked" }
        ),
        None => format!("{title}: I found no files and no Git history to read."),
    }
}

/// The newest file's date, and whether every folder was looked at.
fn last_change(dir: &Path, deadline: Instant) -> (Option<i64>, bool) {
    let mut latest = None;
    let mut seen = 0;
    let mut waiting = std::collections::VecDeque::from([dir.to_path_buf()]);
    while let Some(folder) = waiting.pop_front() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            seen += 1;
            if seen > MAX_ENTRIES || Instant::now() > deadline {
                return (latest, false);
            }
            let name: OsString = entry.file_name();
            let name = name.to_string_lossy();
            let skipped = ["node_modules", "build", "target"].contains(&name.as_ref());
            // Neither of these follows a link.
            let Ok(info) = entry.metadata() else { continue };
            if name.starts_with('.') || info.is_dir() && skipped {
                continue;
            }
            if info.is_dir() {
                waiting.push_back(entry.path());
            } else if info.is_file() {
                let at = info.modified().ok().and_then(|t| {
                    let since = t.duration_since(UNIX_EPOCH).ok()?;
                    i64::try_from(since.as_secs()).ok()
                });
                latest = latest.max(at);
            }
        }
    }
    (latest, true)
}

// What its own files say

/// The first lines under a status or next-steps heading, if a file has one.
fn written_status(dir: &Path) -> Vec<String> {
    let mut files: Vec<(usize, String)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|n| Some((rank(&n)?, n)))
        .collect();
    files.sort();
    for (_, name) in files {
        let Some(text) = read(&dir.join(&name)) else {
            continue;
        };
        if let Some((heading, lines)) = section(&redact::redact(&text, &[])) {
            let mut out = vec![format!("{heading}, from {name}:")];
            out.extend(lines.into_iter().map(|l| format!("• {l}")));
            return out;
        }
    }
    Vec::new()
}

fn rank(file: &str) -> Option<usize> {
    let lower = file.to_lowercase();
    let (stem, ending) = lower.split_once('.').unwrap_or((&lower, ""));
    if !["", "md", "markdown", "txt"].contains(&ending) {
        return None;
    }
    ["status", "todo", "tasks", "readme"]
        .iter()
        .position(|n| *n == stem)
}

fn read(path: &Path) -> Option<String> {
    let file = OpenOptions::new()
        .read(true)
        // Not through a link, and not stuck on a pipe.
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn heading(line: &str) -> Option<(usize, &str)> {
    let level = line.chars().take_while(|c| *c == '#').count();
    let text = line[level..].strip_prefix(' ')?;
    (1..=6).contains(&level).then_some((level, text.trim()))
}

/// "Status", "Next steps (December)", "Not in yet (next steps)".
fn is_status(heading: &str) -> bool {
    const KNOWN: &[&str] = &[
        "status",
        "current status",
        "project status",
        "current state",
        "progress",
        "next",
        "next steps",
        "next step",
        "whats next",
        "to do",
        "todo",
        "remaining",
        "remaining work",
    ];
    heading
        .to_lowercase()
        .replace(" - ", ":")
        .split([':', '(', ')', '—', '–', '|'])
        .any(|part| {
            let words: String = part
                .chars()
                .filter(|c| !"'’".contains(*c))
                .map(|c| if c.is_alphanumeric() { c } else { ' ' })
                .collect();
            let words: Vec<&str> = words.split_whitespace().collect();
            KNOWN.contains(&words.join(" ").as_str())
        })
}

fn section(text: &str) -> Option<(String, Vec<String>)> {
    let mut found: Option<(usize, String)> = None;
    let mut lines: Vec<String> = Vec::new();
    let mut in_code = false;
    // Whether the next line may carry on the last one.
    let mut open = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with("```") || line.starts_with("~~~") {
            in_code = !in_code;
            open = false;
            continue;
        }
        if in_code {
            continue;
        }
        if let Some((level, title)) = heading(line) {
            open = false;
            match &found {
                Some((at, _)) if level <= *at => {
                    if !lines.is_empty() {
                        break;
                    }
                    found = None;
                }
                Some(_) => continue,
                None => {}
            }
            if is_status(title) {
                found = Some((level, clip(&sentence(title), LINE)));
            }
            continue;
        }
        if found.is_some() {
            let words = sentence(line);
            if !words.chars().any(char::is_alphanumeric) {
                open = false;
                continue;
            }
            let full = lines.len() == 3;
            match lines.last_mut() {
                Some(last) if open && !is_item(line) => *last = format!("{last} {words}"),
                _ if full => break,
                _ => lines.push(words),
            }
            open = true;
        }
    }
    let lines: Vec<String> = lines.iter().map(|l| clip(l, LINE)).collect();
    found.filter(|_| !lines.is_empty()).map(|(_, t)| (t, lines))
}

/// "- one", "* one", "1. one", "2) one".
fn is_item(line: &str) -> bool {
    let rest = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let marks: &[&str] = if rest.len() < line.len() {
        &[". ", ") "]
    } else {
        &["- ", "* ", "+ "]
    };
    marks.iter().any(|m| rest.starts_with(m))
}

/// One line of Markdown as plain words. Empty for tables, pictures and HTML.
fn sentence(line: &str) -> String {
    if line.starts_with(['|', '<', '!']) || line.starts_with("[![") {
        return String::new();
    }
    let line = line.trim_start_matches(['>', ' ']);
    let line = ["- ", "* ", "+ "]
        .iter()
        .find_map(|m| line.strip_prefix(m))
        .unwrap_or(line);
    let (line, done) = match line.strip_prefix("[x] ").or(line.strip_prefix("[X] ")) {
        Some(rest) => (rest, "Done: "),
        None => (line.strip_prefix("[ ] ").unwrap_or(line), ""),
    };
    let mut out = String::from(done);
    let mut rest = line;
    // [words](address) → words
    while let Some((before, after)) = rest.split_once('[') {
        let link = after
            .split_once("](")
            .and_then(|(words, tail)| Some((words, tail.split_once(')')?.1)));
        out += before;
        match link {
            Some((words, tail)) => {
                out += words;
                rest = tail;
            }
            None => {
                out.push('[');
                rest = after;
            }
        }
    }
    out += rest;
    plain(&out.replace("**", "").replace('`', ""))
}

// Words

/// Text from the project, for one line of the reply.
fn shown(text: &str) -> String {
    clip(&plain(&redact::redact(text, &[])), LINE)
}

/// One line, without control characters or marks that reorder text.
fn plain(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| !matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}'))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn clip(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.into();
    }
    let short: String = text.chars().take(most - 1).collect();
    format!("{}…", short.trim_end())
}

/// "today", "yesterday", "on 5 December", "on 5 December 2025".
fn day(at: i64, now: i64) -> String {
    match courses::local_day(now) - courses::local_day(at) {
        0 => return "today".into(),
        1 => return "yesterday".into(),
        _ => {}
    }
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let (then, today) = (notes::stamp(at), notes::stamp(now));
    let date = then.split(' ').next().unwrap_or_default();
    let mut parts = date.split('-');
    let year = parts.next().unwrap_or_default();
    let month = parts.next().and_then(|m| m.parse::<usize>().ok());
    let number = parts.next().and_then(|d| d.parse::<u8>().ok());
    let (Some(month), Some(number)) = (month, number) else {
        return format!("on {date}");
    };
    let name = MONTHS[(month + 11) % 12];
    if today.starts_with(year) {
        format!("on {number} {name}")
    } else {
        format!("on {number} {name} {year}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::os::unix::fs::{PermissionsExt, symlink};

    /// 2026-12-23, noon UTC.
    const NOW: i64 = 1_798_027_200;

    struct Projects(PathBuf);

    impl Drop for Projects {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    impl Projects {
        fn new(tag: &str) -> Self {
            let base =
                std::env::temp_dir().join(format!("friday-projects-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&base);
            fs::create_dir_all(base.join("Projects")).unwrap();
            Projects(fs::canonicalize(base).unwrap())
        }

        fn root(&self) -> PathBuf {
            self.0.join("Projects")
        }

        fn write(&self, file: &str, text: &str) {
            let path = self.root().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        fn git(&self, project: &str, args: &[&str]) {
            let out = Command::new("/usr/bin/git")
                .arg("-C")
                .arg(self.root().join(project))
                .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
                .args(["-c", "commit.gpgSign=false"])
                .args(args)
                .env("GIT_COMMITTER_DATE", format!("{} +0000", NOW - 5 * 86_400))
                .output()
                .unwrap();
            assert!(out.status.success(), "{args:?}: {out:?}");
        }

        fn commit(&self, project: &str, subject: &str) {
            self.git(project, &["add", "-A"]);
            self.git(project, &["commit", "-q", "--allow-empty", "-m", subject]);
        }

        fn ask(&self, project: &str) -> Result<String, String> {
            report(&json!({ "project": project }), &self.root(), NOW)
        }
    }

    #[test]
    fn names_match_as_they_are_said() {
        let names = || {
            ["Sunrise_Lamp", "Tea-Timer", "TeaShop", "QBoard", "Videos"]
                .map(String::from)
                .to_vec()
        };
        for said in [
            "sunrise lamp",
            "Sun rise Lamp project",
            "sunrise",
            "lamp",
            "SUNRISE-LAMP",
        ] {
            assert_eq!(find(said, names()).unwrap(), "Sunrise_Lamp", "{said}");
        }
        assert_eq!(find("Q board", names()).unwrap(), "QBoard");
        assert_eq!(find("board", names()).unwrap(), "QBoard");
        assert_eq!(
            find("tea", names()).unwrap_err(),
            "2 projects match tea: Tea-Timer, TeaShop. Ask again with the full name."
        );
        for none in ["ideos", "rocket", "te"] {
            assert!(find(none, names()).unwrap_err().contains("no project"));
        }
        // A whole name wins over longer ones.
        let two = vec!["Tea-Timer".to_string(), "Tea".to_string()];
        assert_eq!(find("tea", two).unwrap(), "Tea");
    }

    #[test]
    fn says_where_a_git_project_stands() {
        let p = Projects::new("git");
        p.write(
            "Tea_Timer/README.md",
            "# Tea\nHello\n\n## Status\n\n- [x] Rings\n- [ ] A **louder** [bell](http://x)\n\n## Use\nno\n",
        );
        p.git("Tea_Timer", &["init", "-q", "-b", "main"]);
        for subject in [
            "one",
            "two",
            "three",
            "token sk-proj-AbCdEfGhIjKlMnOpQrStUv",
        ] {
            p.commit("Tea_Timer", subject);
        }
        p.write("Tea_Timer/new/a.txt", "");
        p.write("Tea_Timer/new/b.txt", "");
        assert_eq!(
            p.ask("tea timer project").unwrap(),
            "Tea Timer: last commit on 18 December, on branch main. 2 files are not committed.\n\
             Latest commits:\n• token [secret]\n• three\n• two\n\
             Status, from README.md:\n• Done: Rings\n• A louder bell"
        );
    }

    #[test]
    fn an_empty_repository_is_not_an_error() {
        let p = Projects::new("empty");
        p.write("Tea/a.txt", "");
        p.git("Tea", &["init", "-q", "-b", "main"]);
        assert_eq!(
            p.ask("tea").unwrap(),
            "Tea: I could read no commits, on branch main. 1 file is not committed."
        );
    }

    #[test]
    fn runs_nothing_a_repository_names_and_changes_nothing() {
        let p = Projects::new("config");
        let ran = p.0.join("ran");
        let program = p.0.join("program.sh");
        fs::write(
            &program,
            format!("#!/bin/sh\necho $0 >> '{}'\ncat\n", ran.display()),
        )
        .unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let program = program.display().to_string();
        p.write("Tea/a.txt", "a");
        p.git("Tea", &["init", "-q", "-b", "main"]);
        p.commit("Tea", "one");
        p.write("Tea/.gitattributes", "*.txt filter=x=y diff=x\n");
        p.write("Tea/a.txt", "b");
        for name in [
            "core.fsmonitor",
            "core.pager",
            "pager.log",
            "filter.x=y.clean",
            "filter.x=y.process",
            "diff.external",
            "diff.x.textconv",
            "gpg.program",
        ] {
            p.git("Tea", &["config", name, &program]);
        }
        p.git("Tea", &["config", "filter.x=y.required", "true"]);
        p.git("Tea", &["config", "log.showSignature", "true"]);
        let hooks = p.root().join("Tea/.git/hooks/post-index-change");
        fs::create_dir_all(hooks.parent().unwrap()).unwrap();
        fs::copy(&program, hooks).unwrap();
        // The setup itself may have run some of them.
        let _ = fs::remove_file(&ran);
        let index = fs::read(p.root().join("Tea/.git/index")).unwrap();

        let reply = p.ask("tea").unwrap();
        assert!(reply.contains("2 files are not committed"), "{reply}");
        assert!(!ran.exists(), "{}", fs::read_to_string(&ran).unwrap());
        assert_eq!(fs::read(p.root().join("Tea/.git/index")).unwrap(), index);
        // The trap works: plain Git does run it.
        let _ = Command::new("/usr/bin/git")
            .arg("-C")
            .arg(p.root().join("Tea"))
            .arg("status")
            .output();
        assert!(ran.exists());
    }

    #[test]
    fn never_leaves_the_projects_folder() {
        let p = Projects::new("links");
        let outside = p.0.join("Outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("STATUS.md"), "# Status\nprivate\n").unwrap();
        symlink(&outside, p.root().join("Linked")).unwrap();
        assert!(p.ask("linked").unwrap_err().contains("no project"));
        assert!(p.ask("../Outside").unwrap_err().contains("no project"));

        // A file, a history and a work tree that point outside.
        p.write("Tea/a.txt", "");
        symlink(outside.join("STATUS.md"), p.root().join("Tea/STATUS.md")).unwrap();
        p.git("Tea", &["init", "-q"]);
        p.commit("Tea", "private");
        fs::rename(p.root().join("Tea/.git"), p.0.join("history")).unwrap();
        symlink(p.0.join("history"), p.root().join("Tea/.git")).unwrap();
        let reply = p.ask("tea").unwrap();
        assert!(!reply.contains("private"), "{reply}");
        assert!(reply.contains("no Git history"), "{reply}");

        p.write("Cup/a.txt", "");
        p.git("Cup", &["init", "-q"]);
        p.git(
            "Cup",
            &["config", "core.worktree", &outside.display().to_string()],
        );
        assert!(p.ask("cup").unwrap().contains("no Git history"));
    }

    #[test]
    fn without_git_it_gives_the_newest_date() {
        let p = Projects::new("plain");
        let at = |file: &str, days: u64| {
            p.write(file, "");
            let file = fs::File::options()
                .write(true)
                .open(p.root().join(file))
                .unwrap();
            let when = UNIX_EPOCH + Duration::from_secs(NOW as u64 - days * 86_400);
            file.set_modified(when).unwrap();
        };
        at("Tea/src/deep/a.txt", 400);
        assert!(p.ask("tea").unwrap().contains("on 18 November 2025"));
        at("Tea/b.txt", 1);
        for skipped in [".cache/x", "node_modules/x", "build/x", "a/target/x"] {
            at(&format!("Tea/{skipped}"), 0);
        }
        assert_eq!(
            p.ask("tea").unwrap(),
            "Tea: files last changed yesterday. I found no Git history to read."
        );
    }

    #[test]
    fn only_a_clear_heading_counts() {
        for yes in [
            "Status",
            "🚧 Status: December",
            "What's next?",
            "To-do",
            "Not in yet (next steps)",
        ] {
            assert!(is_status(yes), "{yes}");
        }
        for no in ["Status codes", "Next.js", "How it works", "Todo app"] {
            assert!(!is_status(no), "{no}");
        }
        let (title, lines) = section(
            "# A\n```\n# Status\nno\n```\n## Next steps\n<img>\n| a |\n### Soon\n1. one\n   more\n2. two\n\nthree\nfour\n\nfive",
        )
        .unwrap();
        assert_eq!(title, "Next steps");
        assert_eq!(lines, ["1. one more", "2. two", "three four"]);
        assert!(section("# Status\n\n# Other\ntext").is_none());
        assert_eq!(rank("todo.md"), Some(1));
        assert_eq!(rank("README"), Some(3));
        assert_eq!(rank("status.rs"), None);
        assert_eq!(rank("readme.hi.md"), None);
    }

    #[test]
    fn long_lines_and_odd_characters_are_tidied() {
        assert_eq!(shown("a\u{1b}[31m\u{202e}b\n c"), "a [31mb c");
        assert_eq!(shown(&"x".repeat(500)).chars().count(), LINE);
        assert_eq!(
            report(&json!({}), Path::new("/nowhere"), NOW).unwrap_err(),
            "Which project?"
        );
    }
}
