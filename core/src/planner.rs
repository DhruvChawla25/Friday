// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Exam/study planner: from a list of exams, a day-by-day revision plan up
//! to the last exam. The day before an exam is for that subject; other days
//! rotate through the subjects still to come, nearest exam first.
//!
//! `exams.txt`, one exam per line: `2026-12-19 Maths` (lines starting with
//! `#` are comments).

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exam {
    /// Days since 1970-01-01.
    pub day: i64,
    pub subject: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    Exam(String),
    /// Revise this subject; `last_chance` when its exam is the next day.
    Revise {
        subject: String,
        last_chance: bool,
    },
}

/// `exams.txt` next to the task database.
pub fn default_file() -> PathBuf {
    crate::tasks::default_db_path().with_file_name("exams.txt")
}

/// Days since 1970-01-01 for a calendar date (proleptic Gregorian).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Parses `YYYY-MM-DD` into days since 1970-01-01.
pub fn parse_date(text: &str) -> Option<i64> {
    let mut parts = text.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let d: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let day = days_from_civil(y, m, d);
    // Reject dates like 2026-02-30 by checking the round trip.
    (crate::audit::date(day * 86_400) == format!("{y:04}-{m:02}-{d:02}")).then_some(day)
}

/// Reads the exams; bad lines are reported, not guessed.
pub fn parse(text: &str) -> (Vec<Exam>, Vec<String>) {
    let mut exams = Vec::new();
    let mut errors = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parsed = line
            .split_once(char::is_whitespace)
            .and_then(|(date, subject)| {
                let subject = subject.trim();
                Some(Exam {
                    day: parse_date(date)?,
                    subject: (!subject.is_empty()).then(|| subject.to_string())?,
                })
            });
        match parsed {
            Some(e) => exams.push(e),
            None => errors.push(format!("line {}: expected \"YYYY-MM-DD Subject\"", i + 1)),
        }
    }
    exams.sort_by_key(|e| e.day);
    (exams, errors)
}

/// The plan for each day from `today` to the last exam.
pub fn plan(exams: &[Exam], today: i64) -> Vec<(i64, Vec<Plan>)> {
    let Some(last) = exams.iter().map(|e| e.day).max() else {
        return Vec::new();
    };
    let mut rotation = 0usize;
    (today..=last)
        .map(|day| {
            let mut items: Vec<Plan> = exams
                .iter()
                .filter(|e| e.day == day)
                .map(|e| Plan::Exam(e.subject.clone()))
                .collect();
            let tomorrow: Vec<&Exam> = exams.iter().filter(|e| e.day == day + 1).collect();
            if !tomorrow.is_empty() {
                items.extend(tomorrow.iter().map(|e| Plan::Revise {
                    subject: e.subject.clone(),
                    last_chance: true,
                }));
            } else if items.is_empty() {
                let upcoming: Vec<&Exam> = exams.iter().filter(|e| e.day > day).collect();
                if !upcoming.is_empty() {
                    let e = upcoming[rotation % upcoming.len()];
                    rotation += 1;
                    items.push(Plan::Revise {
                        subject: e.subject.clone(),
                        last_chance: false,
                    });
                }
            }
            (day, items)
        })
        .collect()
}

const WEEKDAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];

/// The plan as text, one line per day.
pub fn render(days: &[(i64, Vec<Plan>)]) -> String {
    if days.is_empty() {
        return "No upcoming exams. Add them to exams.txt as \"YYYY-MM-DD Subject\".\n".into();
    }
    let mut out = String::new();
    for (day, items) in days {
        let text: Vec<String> = items
            .iter()
            .map(|p| match p {
                Plan::Exam(s) => format!("EXAM: {s}"),
                Plan::Revise {
                    subject,
                    last_chance: true,
                } => format!("Revise {subject} (exam tomorrow)"),
                Plan::Revise { subject, .. } => format!("Revise {subject}"),
            })
            .collect();
        out.push_str(&format!(
            "{} {}  {}\n",
            crate::audit::date(day * 86_400),
            WEEKDAYS[day.rem_euclid(7) as usize],
            if text.is_empty() {
                "Rest".into()
            } else {
                text.join(" · ")
            }
        ));
    }
    out
}

/// `fridayd plan [file]`.
pub fn run_cli(file: &Path, now: i64) -> Result<String, String> {
    run_cli_with(file, now, false)
}

/// `fridayd plan [file] [--today]`: the whole plan, or only today's line.
pub fn run_cli_with(file: &Path, now: i64, today_only: bool) -> Result<String, String> {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let (exams, errors) = parse(&text);
    if !errors.is_empty() {
        return Err(format!("{}:\n{}", file.display(), errors.join("\n")));
    }
    let days = plan(&exams, now.div_euclid(86_400));
    if today_only {
        return Ok(match days.first() {
            Some(day) => render(std::slice::from_ref(day)),
            None => "No upcoming exams.\n".into(),
        });
    }
    Ok(render(&days))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(
            parse_date("2026-12-19").map(|d| d * 86_400 / 86_400),
            Some(20_806)
        );
        assert_eq!(crate::audit::date(20_806 * 86_400), "2026-12-19");
        assert_eq!(parse_date("2024-02-29"), Some(days_from_civil(2024, 2, 29)));
        assert_eq!(parse_date("2026-02-30"), None);
        assert_eq!(parse_date("2026-13-01"), None);
        assert_eq!(parse_date("19-12-2026"), None);
        assert_eq!(
            WEEKDAYS[parse_date("2026-12-13").unwrap().rem_euclid(7) as usize],
            "Sun"
        );
    }

    #[test]
    fn parses_and_reports_bad_lines() {
        let (exams, errors) =
            parse("# my exams\n2026-12-19 Maths\n\n2026-12-16 Physics II\nbad line\n2026-12-17");
        assert_eq!(
            exams.iter().map(|e| e.subject.as_str()).collect::<Vec<_>>(),
            vec!["Physics II", "Maths"]
        );
        assert_eq!(
            errors,
            vec![
                "line 5: expected \"YYYY-MM-DD Subject\"",
                "line 6: expected \"YYYY-MM-DD Subject\""
            ]
        );
    }

    #[test]
    fn plan_text() {
        let (exams, _) = parse("2026-12-16 Physics\n2026-12-19 Maths");
        let today = parse_date("2026-12-13").unwrap();
        assert_eq!(
            render(&plan(&exams, today)),
            "2026-12-13 Sun  Revise Physics\n\
             2026-12-14 Mon  Revise Maths\n\
             2026-12-15 Tue  Revise Physics (exam tomorrow)\n\
             2026-12-16 Wed  EXAM: Physics\n\
             2026-12-17 Thu  Revise Maths\n\
             2026-12-18 Fri  Revise Maths (exam tomorrow)\n\
             2026-12-19 Sat  EXAM: Maths\n"
        );
    }

    #[test]
    fn today_only() {
        let dir = std::env::temp_dir().join(format!("friday-plan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("exams.txt");
        std::fs::write(&file, "2026-12-16 Physics\n2026-12-19 Maths\n").unwrap();
        let now = parse_date("2026-12-15").unwrap() * 86_400 + 3600;
        assert_eq!(
            run_cli_with(&file, now, true).unwrap(),
            "2026-12-15 Tue  Revise Physics (exam tomorrow)\n"
        );
        assert_eq!(run_cli_with(&file, now, false).unwrap().lines().count(), 5);
        assert_eq!(
            run_cli_with(&file, now + 30 * 86_400, true).unwrap(),
            "No upcoming exams.\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn back_to_back_exams_and_nothing_left() {
        let (exams, _) = parse("2026-12-14 A\n2026-12-15 B");
        let today = parse_date("2026-12-14").unwrap();
        let p = plan(&exams, today);
        assert_eq!(
            p[0].1,
            vec![
                Plan::Exam("A".into()),
                Plan::Revise {
                    subject: "B".into(),
                    last_chance: true
                }
            ]
        );
        assert!(plan(&exams, today + 10).is_empty());
        assert!(render(&[]).starts_with("No upcoming exams"));
        assert!(
            run_cli(Path::new("/nonexistent/exams.txt"), 0)
                .unwrap()
                .starts_with("No upcoming")
        );
    }
}
