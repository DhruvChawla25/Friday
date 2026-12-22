// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! `note_add`: your notes, one line each in `~/Friday/notes.txt`. A plain file
//! rather than Apple Notes, which would need permission to control Notes and
//! reads what you write as HTML. Friday only ever adds to the file.

use std::fs::OpenOptions;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// Longest note, in characters.
const LIMIT: usize = 2000;

pub fn file(home: &Path) -> PathBuf {
    home.join("Friday/notes.txt")
}

/// The note as one line, so it cannot pass for several.
pub fn tidy(text: &str) -> Result<String, String> {
    let line = text
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    match line.chars().count() {
        0 => Err("What should I note down?".into()),
        n if n > LIMIT => Err(format!("That is too long for a note ({LIMIT} characters).")),
        _ => Ok(line),
    }
}

/// Adds `line` below the others. `stamp` is when, e.g. `2026-12-23 09:05`.
pub fn add(file: &Path, line: &str, stamp: &str) -> Result<String, String> {
    append(file, &format!("{stamp}  {line}\n"))
        .map(|()| format!("Noted in ~/Friday/notes.txt: {line}"))
        .map_err(|e| format!("I could not write the note: {e}."))
}

fn append(file: &Path, line: &str) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut notes = OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .mode(0o600)
        // Never through a link to some other file.
        .custom_flags(libc::O_NOFOLLOW)
        .open(file)?;
    // You may have edited it and left the last line open.
    let mut last = *b"\n";
    if notes.seek(SeekFrom::End(0))? > 0 {
        notes.seek(SeekFrom::End(-1))?;
        notes.read_exact(&mut last)?;
    }
    let gap = if last == *b"\n" { "" } else { "\n" };
    notes.write_all(format!("{gap}{line}").as_bytes())
}

/// `YYYY-MM-DD HH:MM` on this Mac's clock.
pub fn stamp(now: i64) -> String {
    // SAFETY: `tm` is plain numbers and a pointer nobody follows; zero is valid.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let now = now as libc::time_t;
    // SAFETY: both pointers are valid for the length of the call.
    unsafe { libc::localtime_r(&now, &mut tm) };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn home(name: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("friday-notes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        home
    }

    #[test]
    fn notes_are_added_never_replaced() {
        let home = home("add");
        let file = file(&home);
        let reply = add(&file, "buy milk", "2026-12-23 09:05").unwrap();
        assert_eq!(reply, "Noted in ~/Friday/notes.txt: buy milk");
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        // Edited by hand, without a last line break.
        std::fs::write(&file, "mine").unwrap();
        add(&file, "\"; do shell script", "2026-12-23 09:06").unwrap();
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "mine\n2026-12-23 09:06  \"; do shell script\n"
        );
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn never_writes_through_a_link() {
        let home = home("link");
        let other = home.join("other.txt");
        std::fs::write(&other, "keep").unwrap();
        std::fs::create_dir_all(home.join("Friday")).unwrap();
        std::os::unix::fs::symlink(&other, file(&home)).unwrap();
        assert!(add(&file(&home), "x", "now").is_err());
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "keep");
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn one_line_each() {
        assert_eq!(
            tidy(" call\nmum\u{0} at  5 ").as_deref(),
            Ok("call mum at 5")
        );
        assert!(tidy(" \n").is_err());
        assert!(tidy(&"x".repeat(LIMIT + 1)).is_err());
    }

    #[test]
    fn stamps_look_like_a_date_and_time() {
        let stamp = stamp(1_798_000_000);
        assert!(stamp.starts_with("2026-12-2"), "{stamp}");
        assert_eq!(stamp.len(), 16);
    }
}
