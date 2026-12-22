// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Your courses, for the `course_profile` skill and for ranking your work
//! ([`crate::priorities`]).
//!
//! `courses.txt`, one course per line, every detail optional:
//! `Maths | credits 4 | weight 40% | prepared 3/10 | exam 2026-12-28 | effort 6h`
//! (lines starting with `#` are comments). You may edit it by hand: an update
//! rewrites only that course's line and keeps anything it does not understand.

use crate::audit::date;
use crate::planner::{self, Exam, days_from_civil, parse_date};
use serde_json::Value;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_NAME: usize = 80;
/// Exams further away than this are taken for a slip of the pen.
const MAX_DAYS_AHEAD: i64 = 5 * 366;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Course {
    pub name: String,
    pub credits: Option<f64>,
    /// Percent of the final grade.
    pub weight: Option<f64>,
    /// 0 (not at all) to 10 (ready).
    pub prepared: Option<f64>,
    /// Days since 1970-01-01.
    pub exam: Option<i64>,
    /// Hours of work left. Only in the file: the skill has no argument for it.
    pub effort: Option<f64>,
    /// Details in the line that Friday does not understand, kept as written.
    pub extra: Vec<String>,
}

/// `courses.txt` next to `exams.txt`.
pub fn default_file() -> PathBuf {
    planner::default_file().with_file_name("courses.txt")
}

/// The same course, however it is capitalised or spaced.
pub fn key(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// `40`, `40%`, `3/10` or `6h`: a number in range, or nothing.
fn number(text: &str, unit: &str, max: f64) -> Option<f64> {
    let text = text.trim();
    let n: f64 = text
        .strip_suffix(unit)
        .unwrap_or(text)
        .trim()
        .parse()
        .ok()?;
    (0.0..=max).contains(&n).then_some(n)
}

fn credits(text: &str) -> Option<f64> {
    number(text, "credits", 40.0)
}

fn weight(text: &str) -> Option<f64> {
    number(text, "%", 100.0)
}

fn prepared(text: &str) -> Option<f64> {
    number(text, "/10", 10.0)
}

/// A field's name in the file, and what follows it.
fn field(part: &str) -> (&str, &str) {
    part.split_once(char::is_whitespace).unwrap_or((part, ""))
}

/// Keeps the first good value; `false` when this one was not used.
fn fill<T>(slot: &mut Option<T>, value: Option<T>) -> bool {
    if slot.is_some() || value.is_none() {
        return false;
    }
    *slot = value;
    true
}

/// One line of the file. `None`: not a course.
fn parse_line(line: &str) -> Option<Course> {
    let line = line.trim();
    let (name, details) = line.split_once('|')?;
    let name = name.trim();
    if name.is_empty() || line.starts_with('#') {
        return None;
    }
    let mut course = Course {
        name: name.into(),
        ..Course::default()
    };
    for part in details.split('|').map(str::trim).filter(|p| !p.is_empty()) {
        let (what, value) = field(part);
        let used = match what.to_lowercase().as_str() {
            "credits" => fill(&mut course.credits, credits(value)),
            "weight" => fill(&mut course.weight, weight(value)),
            "prepared" => fill(&mut course.prepared, prepared(value)),
            "exam" => fill(&mut course.exam, iso_date(value)),
            "effort" => fill(&mut course.effort, number(value, "h", 1000.0)),
            _ => false,
        };
        if !used {
            course.extra.push(part.into());
        }
    }
    Some(course)
}

fn render_line(c: &Course) -> String {
    let mut parts = vec![c.name.clone()];
    parts.extend(c.credits.map(|n| format!("credits {n}")));
    parts.extend(c.weight.map(|n| format!("weight {n}%")));
    parts.extend(c.prepared.map(|n| format!("prepared {n}/10")));
    parts.extend(c.exam.map(|d| format!("exam {}", date(d * 86_400))));
    parts.extend(c.effort.map(|n| format!("effort {n}h")));
    parts.extend(c.extra.iter().cloned());
    if parts.len() == 1 {
        parts.push(String::new());
    }
    parts.join(" | ").trim_end().into()
}

/// Reads the courses; what it does not understand is reported, not guessed.
pub fn parse(text: &str) -> (Vec<Course>, Vec<String>) {
    let mut courses: Vec<Course> = Vec::new();
    let mut errors = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let n = i + 1;
        match parse_line(line) {
            None => errors.push(format!("line {n}: expected \"Course | credits 4 | …\"")),
            Some(c) if courses.iter().any(|o| key(&o.name) == key(&c.name)) => {
                errors.push(format!("line {n}: {} is already listed above", c.name));
            }
            Some(c) => {
                for extra in &c.extra {
                    errors.push(format!("line {n}: \"{extra}\" is not used"));
                }
                courses.push(c);
            }
        }
    }
    (courses, errors)
}

/// What a file says; a missing file says nothing. Any other failure is an
/// error, so that an unreadable file is never overwritten.
pub fn read(file: &Path) -> Result<String, String> {
    match std::fs::read_to_string(file) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(String::new()),
        other => other.map_err(|e| format!("I cannot read {}: {e}.", file.display())),
    }
}

/// Replaces the file in one step, so a crash leaves the old or the new one.
fn write(file: &Path, text: &str) -> std::io::Result<()> {
    // A link to a file kept elsewhere stays a link.
    let file = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temp = file.with_extension(format!("txt.{}.tmp", std::process::id()));
    let result = (|| {
        let mut out = std::fs::File::create(&temp)?;
        out.write_all(text.as_bytes())?;
        if let Ok(old) = std::fs::metadata(&file) {
            out.set_permissions(old.permissions())?;
        }
        out.sync_all()?;
        std::fs::rename(&temp, &file)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

/// `text` with this course's line replaced, or added at the end. Every other
/// line stays exactly as it was.
fn with_course(text: &str, course: &Course) -> String {
    let mut out = String::new();
    let mut placed = false;
    for line in text.split_inclusive('\n') {
        let same = || parse_line(line).is_some_and(|c| key(&c.name) == key(&course.name));
        if !placed && same() {
            placed = true;
            let content = line.trim_end_matches(['\r', '\n']);
            out.push_str(&render_line(course));
            out.push_str(&line[content.len()..]);
        } else {
            out.push_str(line);
        }
    }
    if !placed {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&render_line(course));
        out.push('\n');
    }
    out
}

/// `2026-12-28`, also with a time after it.
fn iso_date(text: &str) -> Option<i64> {
    let day = text.split(['T', ' ']).next()?;
    // The length keeps absurd years away from the date arithmetic.
    (day.len() == 10).then(|| parse_date(day)).flatten()
}

const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];
/// Day 0, 1 January 1970, was a Thursday.
const WEEKDAYS: [&str; 7] = [
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "monday",
    "tuesday",
    "wednesday",
];

/// An exam date as a person or the model writes it: `2026-12-28`, `tomorrow`,
/// `Monday`, `28 December`, `Dec 28th, 2026`. Without a year: the next one.
pub fn spoken_date(text: &str, today: i64) -> Option<i64> {
    let text = text.trim();
    if let Some(day) = iso_date(text) {
        return Some(day);
    }
    let lower = text.to_lowercase().replace(',', " ");
    let words: Vec<&str> = lower.split_whitespace().collect();
    let word = |list: &[&str], w: &str| {
        w.len() >= 3 && w.is_ascii() && list.iter().filter(|m| m.starts_with(w)).count() == 1
    };
    match words[..] {
        ["today"] => return Some(today),
        ["tomorrow"] => return Some(today + 1),
        [w] if word(&WEEKDAYS, w) => {
            return (today + 1..=today + 7)
                .find(|d| WEEKDAYS[d.rem_euclid(7) as usize].starts_with(w));
        }
        _ => {}
    }
    let (day, month, year) = match words[..] {
        [a, b] if word(&MONTHS, b) => (a, b, None),
        [a, b] if word(&MONTHS, a) => (b, a, None),
        [a, b, y] if word(&MONTHS, b) => (a, b, Some(y)),
        [a, b, y] if word(&MONTHS, a) => (b, a, Some(y)),
        _ => return None,
    };
    let month = MONTHS.iter().position(|m| m.starts_with(month))? + 1;
    let day: u8 = ["st", "nd", "rd", "th"]
        .iter()
        .find_map(|s| day.strip_suffix(s))
        .unwrap_or(day)
        .parse()
        .ok()?;
    let on = |year: i64| parse_date(&format!("{year:04}-{month:02}-{day:02}"));
    match year {
        Some(y) => on(y.parse().ok().filter(|y| (1970..=9999).contains(y))?),
        None => {
            let this_year: i64 = date(today * 86_400).get(..4)?.parse().ok()?;
            [this_year, this_year + 1]
                .into_iter()
                .filter_map(on)
                .find(|d| *d >= today)
        }
    }
}

/// Today where you are: an exam is "tomorrow" by your clock, not by UTC's.
pub fn local_day(now: i64) -> i64 {
    // SAFETY: `tm` is plain data, and both pointers are valid for the call.
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&(now as libc::time_t), &mut tm).is_null() {
            return now.div_euclid(86_400);
        }
        tm
    };
    days_from_civil(
        i64::from(tm.tm_year) + 1900,
        i64::from(tm.tm_mon) + 1,
        i64::from(tm.tm_mday),
    )
}

/// "today", "tomorrow", "in 5 days (2026-12-28)".
pub fn when(day: i64, today: i64) -> String {
    match day - today {
        0 => "today".into(),
        1 => "tomorrow".into(),
        n if n < 0 => format!("on {}, already past", date(day * 86_400)),
        n => format!("in {n} days ({})", date(day * 86_400)),
    }
}

fn plural(n: f64, one: &str) -> String {
    format!("{n} {one}{}", if n == 1.0 { "" } else { "s" })
}

/// What is known about a course in words, then the names of what is not.
pub fn details(c: &Course, today: i64) -> (String, Vec<&'static str>) {
    let mut known = Vec::new();
    let mut missing = Vec::new();
    let mut add = |text: Option<String>, name| match text {
        Some(text) => known.push(text),
        None => missing.push(name),
    };
    add(
        c.exam.map(|d| format!("exam {}", when(d, today))),
        "exam date",
    );
    add(c.credits.map(|n| plural(n, "credit")), "credits");
    add(
        c.weight.map(|n| format!("{n}% of the grade")),
        "grade weight",
    );
    add(
        c.prepared.map(|n| format!("prepared {n}/10")),
        "preparedness",
    );
    add(
        c.effort.map(|n| format!("{} left", plural(n, "hour"))),
        "effort left",
    );
    (known.join(", "), missing)
}

/// "Maths: exam tomorrow, 4 credits. Not set: effort left."
pub fn describe(c: &Course, today: i64) -> String {
    let (known, missing) = details(c, today);
    let known = if known.is_empty() {
        "no details yet".into()
    } else {
        known
    };
    if missing.is_empty() {
        return format!("{}: {known}.", c.name);
    }
    format!("{}: {known}. Not set: {}.", c.name, missing.join(", "))
}

/// Checks a course's name. The file's own separators cannot be part of it.
fn course_name(value: &Value) -> Result<String, String> {
    let raw = value.as_str().unwrap_or_default();
    // Line breaks and marks that hide or reorder text.
    let odd = |c: char| {
        c.is_control()
            || matches!(c, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
    };
    let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err("Which course?".into());
    }
    if name.chars().count() > MAX_NAME {
        return Err(format!(
            "That course name is too long. Keep it under {MAX_NAME} characters."
        ));
    }
    if raw.contains(odd) || name.contains('|') || name.starts_with('#') {
        return Err("A course name can only be plain words on one line, without \"|\".".into());
    }
    Ok(name)
}

/// An optional argument as text: the model writes 4, "4" or leaves it empty.
fn given(value: &Value) -> Result<Option<String>, String> {
    match value {
        Value::Null => Ok(None),
        Value::Number(n) => Ok(Some(n.to_string())),
        Value::String(s) if s.trim().is_empty() => Ok(None),
        Value::String(s) if s.chars().count() <= 40 && !s.contains(char::is_control) => {
            Ok(Some(s.trim().to_string()))
        }
        _ => Err("I did not understand those course details.".into()),
    }
}

/// The new values in a `course_profile` call. Nothing is saved unless all are good.
fn changes(args: &Value, name: String, today: i64) -> Result<Course, String> {
    let check = |arg: &str, read: fn(&str) -> Option<f64>, why: &str| {
        given(&args[arg])?
            .map(|t| read(&t).ok_or(why.to_string()))
            .transpose()
    };
    let exam = match given(&args["exam_date"])? {
        None => None,
        Some(text) => {
            let day = spoken_date(&text, today)
                .ok_or("I need the exam date like 2026-12-28 or 28 December.")?;
            if day < today {
                return Err(format!("{} has already passed.", date(day * 86_400)));
            }
            if day > today + MAX_DAYS_AHEAD {
                return Err(format!("{} is too far away.", date(day * 86_400)));
            }
            Some(day)
        }
    };
    Ok(Course {
        name,
        credits: check("credits", credits, "Credits go from 0 to 40.")?,
        weight: check("grade_weight", weight, "Grade weight goes from 0 to 100%.")?,
        prepared: check("prepared", prepared, "Preparedness goes from 0 to 10.")?,
        exam,
        ..Course::default()
    })
}

/// Takes the new values over the old ones, and drops unusable old text for them.
fn update(old: &mut Course, new: &Course) {
    let mut replaced = Vec::new();
    let mut set = |slot: &mut Option<f64>, value: Option<f64>, name| {
        if value.is_some() {
            *slot = value;
            replaced.push(name);
        }
    };
    set(&mut old.credits, new.credits, "credits");
    set(&mut old.weight, new.weight, "weight");
    set(&mut old.prepared, new.prepared, "prepared");
    if new.exam.is_some() {
        old.exam = new.exam;
        replaced.push("exam");
    }
    old.extra
        .retain(|part| !replaced.contains(&field(part).0.to_lowercase().as_str()));
}

/// Fills in a missing date from `exams.txt`: the next exam in that subject.
fn next_exam(exams: &[Exam], name: &str, today: i64) -> Option<i64> {
    exams
        .iter()
        .filter(|e| e.day >= today && key(&e.subject) == key(name))
        .map(|e| e.day)
        .min()
}

/// The `course_profile` skill: saves the details it is given, or reads the
/// profile back when there are none.
pub fn profile(file: &Path, exams_file: &Path, args: &Value, today: i64) -> Result<String, String> {
    /// The app's connections run side by side; two updates must not lose one.
    static WRITING: Mutex<()> = Mutex::new(());

    let name = course_name(&args["course"])?;
    let new = changes(args, name, today)?;
    let saving = new.credits.is_some()
        || new.weight.is_some()
        || new.prepared.is_some()
        || new.exam.is_some();
    let _guard = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let text = read(file)?;
    let (courses, _) = parse(&text);
    let old = courses.into_iter().find(|c| key(&c.name) == key(&new.name));
    let listed = next_exam(&planner::parse(&read(exams_file)?).0, &new.name, today);
    if !saving && old.is_none() && listed.is_none() {
        return Ok(format!(
            "I have nothing saved for {}. Tell me its credits, grade weight, exam date or how prepared you are.",
            new.name
        ));
    }
    let mut course = old.unwrap_or(Course {
        name: new.name.clone(),
        ..Course::default()
    });
    if saving {
        update(&mut course, &new);
        write(file, &with_course(&text, &course))
            .map_err(|e| format!("I could not save {}: {e}.", course.name))?;
    }
    let differs = match (course.exam, listed) {
        (Some(own), Some(other)) if own != other => {
            format!(" exams.txt has an exam for it on {}.", date(other * 86_400))
        }
        _ => String::new(),
    };
    course.exam = course.exam.or(listed);
    Ok(format!(
        "{}{}{differs}",
        if saving { "Saved. " } else { "" },
        describe(&course, today)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const TODAY: &str = "2026-12-23";

    fn day(text: &str) -> i64 {
        parse_date(text).unwrap()
    }

    /// An empty folder of its own, removed afterwards.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("friday-courses-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Folder(dir)
        }

        fn file(&self) -> PathBuf {
            self.0.join("courses.txt")
        }

        fn ask(&self, args: Value) -> Result<String, String> {
            profile(&self.file(), &self.0.join("exams.txt"), &args, day(TODAY))
        }

        fn text(&self) -> String {
            std::fs::read_to_string(self.file()).unwrap()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn saves_updates_and_reads_back() {
        let f = Folder::new("save");
        assert_eq!(
            f.ask(json!({"course": "Maths", "credits": 4.0, "grade_weight": "40%", "exam_date": "2026-12-28"}))
                .unwrap(),
            "Saved. Maths: exam in 5 days (2026-12-28), 4 credits, 40% of the grade. \
             Not set: preparedness, effort left."
        );
        f.ask(json!({"course": " maths ", "prepared": "3/10", "credits": null, "exam_date": ""}))
            .unwrap();
        assert_eq!(
            f.text(),
            "Maths | credits 4 | weight 40% | prepared 3/10 | exam 2026-12-28\n"
        );
        let before = f.text();
        assert!(
            f.ask(json!({"course": "MATHS"}))
                .unwrap()
                .starts_with("Maths: exam in 5 days")
        );
        assert_eq!(f.text(), before);
        // Nothing but the file itself is left behind.
        assert_eq!(std::fs::read_dir(&f.0).unwrap().count(), 1);
    }

    #[test]
    fn reading_an_unknown_course_saves_nothing() {
        let f = Folder::new("unknown");
        assert!(
            f.ask(json!({"course": "Art"}))
                .unwrap()
                .starts_with("I have nothing saved for Art.")
        );
        assert!(!f.file().exists());
        std::fs::write(f.0.join("exams.txt"), "2026-12-24 Art\n").unwrap();
        assert!(
            f.ask(json!({"course": "art"}))
                .unwrap()
                .starts_with("art: exam tomorrow. Not set: credits")
        );
        assert!(
            f.ask(json!({"course": "Art", "exam_date": "2026-12-30"}))
                .unwrap()
                .ends_with("exams.txt has an exam for it on 2026-12-24.")
        );
    }

    #[test]
    fn hand_written_lines_survive_an_update() {
        let f = Folder::new("keep");
        std::fs::write(
            f.file(),
            "# Semester 3\r\nask about the lab\r\n  Physics|credits  3 | teacher Rao | prepared well\r\nArt | effort 2h",
        )
        .unwrap();
        f.ask(json!({"course": "physics", "prepared": 7})).unwrap();
        f.ask(json!({"course": "Maths", "credits": 4})).unwrap();
        assert_eq!(
            f.text(),
            "# Semester 3\r\nask about the lab\r\nPhysics | credits 3 | prepared 7/10 | teacher Rao\r\n\
             Art | effort 2h\nMaths | credits 4\n"
        );
    }

    #[test]
    fn bad_details_are_refused_and_nothing_is_written() {
        let f = Folder::new("refuse");
        for bad in [
            json!({}),
            json!({"course": 5}),
            json!({"course": "  ", "credits": 4}),
            json!({"course": "a|b", "credits": 4}),
            json!({"course": "# a", "credits": 4}),
            json!({"course": "a\nb | credits 9", "credits": 4}),
            json!({"course": "a\u{202E}b", "credits": 4}),
            json!({"course": "x".repeat(81), "credits": 4}),
            json!({"course": "a", "credits": -1}),
            json!({"course": "a", "credits": "NaN"}),
            json!({"course": "a", "credits": true}),
            json!({"course": "a", "grade_weight": 101}),
            json!({"course": "a", "prepared": 11}),
            json!({"course": "a", "prepared": "inf"}),
            json!({"course": "a", "exam_date": "2026-02-30"}),
            json!({"course": "a", "exam_date": "2026-12-22"}),
            json!({"course": "a", "exam_date": "9999-12-22"}),
            json!({"course": "a", "exam_date": "99999999999999999999-01-01"}),
            json!({"course": "a", "exam_date": "soon"}),
            json!({"course": "a", "credits": 4, "prepared": "very"}),
        ] {
            assert!(f.ask(bad.clone()).is_err(), "{bad}");
        }
        assert!(!f.file().exists());
    }

    #[test]
    fn an_unreadable_file_is_never_overwritten() {
        let f = Folder::new("binary");
        std::fs::write(f.file(), [0xFF, 0xFE, 0x00]).unwrap();
        assert!(f.ask(json!({"course": "a", "credits": 4})).is_err());
        assert_eq!(std::fs::read(f.file()).unwrap(), [0xFF, 0xFE, 0x00]);
    }

    #[test]
    fn a_linked_file_stays_a_link_and_keeps_its_mode() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let f = Folder::new("link");
        let real = f.0.join("real.txt");
        std::fs::write(&real, "").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
        symlink(&real, f.file()).unwrap();
        f.ask(json!({"course": "a", "credits": 4})).unwrap();
        assert!(f.file().is_symlink());
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "a | credits 4\n");
        let mode = std::fs::metadata(&real).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn parsing_reports_what_it_cannot_use() {
        let (courses, errors) = parse(
            "# x\nMaths | credits 4 | credits 5\nnotes\nmaths | credits 1\nArt |\n| credits 2",
        );
        assert_eq!(courses.len(), 2);
        assert_eq!(courses[0].credits, Some(4.0));
        assert_eq!(
            errors,
            [
                "line 2: \"credits 5\" is not used",
                "line 3: expected \"Course | credits 4 | …\"",
                "line 4: maths is already listed above",
                "line 6: expected \"Course | credits 4 | …\"",
            ]
        );
    }

    #[test]
    fn dates_in_words() {
        let today = day(TODAY); // a Wednesday
        let on = |text| spoken_date(text, today).map(|d| date(d * 86_400));
        for (text, want) in [
            ("2026-12-28", "2026-12-28"),
            ("2026-12-28T09:00:00", "2026-12-28"),
            ("tomorrow", "2026-12-24"),
            ("Monday", "2026-12-28"),
            ("wednesday", "2026-12-30"),
            ("28 December", "2026-12-28"),
            ("Dec 28th, 2026", "2026-12-28"),
            ("3rd jan", "2027-01-03"),
            ("23 december", "2026-12-23"),
        ] {
            assert_eq!(on(text).as_deref(), Some(want), "{text}");
        }
        for bad in ["", "ju", "31 feb", "0 may", "5 5", "28 december x", "é 5"] {
            assert_eq!(on(bad), None, "{bad}");
        }
    }
}
