// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! What to work on first, for the `prioritize` skill: your courses
//! (`courses.txt`) and exams (`exams.txt`) in one ranked list, with the reason
//! on every line. Details you have not given are named, never made up.

use crate::audit::date;
use crate::courses::{self, Course, key};
use crate::planner::{self, Exam, parse_date};
use serde_json::Value;
use std::path::Path;

/// More than this is not a priority any more.
const SHOWN: usize = 10;

/// How much `item` matters on `day`; higher comes first. `most_credits` is the
/// largest number of credits in the list.
///
/// | Reason       | Points                                                    |
/// |--------------|-----------------------------------------------------------|
/// | Deadline     | 150 for an exam that day, 100 the day before, then 60 × 7 / (7 + days left); 0 without a date |
/// | Credits      | up to 20, compared with the course with the most          |
/// | Grade weight | up to 10, at 100% of the grade                            |
/// | Preparedness | up to 7, when not prepared at all                         |
/// | Effort left  | up to 3, from 20 hours                                    |
///
/// The order is rule 8 of `ai/prompts/system.md`. Everything after the deadline
/// adds up to 40 at most, so an exam today comes before one tomorrow, and both
/// before anything later. A missing detail adds nothing.
pub fn score(item: &Course, day: i64, most_credits: f64) -> f64 {
    let deadline = match item.exam.map(|e| e - day) {
        None => 0.0,
        Some(left) if left <= 0 => 150.0,
        Some(1) => 100.0,
        Some(left) => 60.0 * 7.0 / (7.0 + left as f64),
    };
    let credits = match item.credits {
        Some(n) if most_credits > 0.0 => 20.0 * (n / most_credits).min(1.0),
        _ => 0.0,
    };
    let weight = item.weight.map_or(0.0, |n| n / 10.0);
    let unprepared = item.prepared.map_or(0.0, |n| 7.0 * (10.0 - n) / 10.0);
    let effort = item.effort.map_or(0.0, |n| 3.0 * n.min(20.0) / 20.0);
    deadline + credits + weight + unprepared + effort
}

/// Highest score first. Ties: the earlier exam, more credits, then the name.
pub fn rank(mut items: Vec<Course>, day: i64) -> Vec<Course> {
    let most = items.iter().filter_map(|c| c.credits).fold(0.0, f64::max);
    let by_score = |a: &Course, b: &Course| score(b, day, most).total_cmp(&score(a, day, most));
    let by_credits = |a: &Course, b: &Course| {
        let of = |c: &Course| c.credits.unwrap_or(-1.0);
        of(b).total_cmp(&of(a))
    };
    items.sort_by(|a, b| {
        by_score(a, b)
            .then_with(|| match (a.exam, b.exam) {
                (Some(x), Some(y)) => x.cmp(&y),
                (x, y) => y.is_some().cmp(&x.is_some()),
            })
            .then_with(|| by_credits(a, b))
            .then_with(|| key(&a.name).cmp(&key(&b.name)))
    });
    items
}

/// Courses and exams still to come on `day`, each exam once. An exam with a
/// course's name gets that course's details; a course whose exams are all over
/// is left out.
pub fn merge(courses: &[Course], exams: &[Exam], day: i64) -> Vec<Course> {
    let mut items: Vec<Course> = Vec::new();
    for course in courses {
        let mut days: Vec<i64> = exams
            .iter()
            .filter(|e| key(&e.subject) == key(&course.name))
            .map(|e| e.day)
            .chain(course.exam)
            .collect();
        days.sort_unstable();
        days.dedup();
        if days.is_empty() {
            items.push(course.clone());
        }
        items.extend(days.into_iter().filter(|d| *d >= day).map(|d| Course {
            exam: Some(d),
            ..course.clone()
        }));
    }
    for exam in exams.iter().filter(|e| e.day >= day) {
        let same = |c: &Course| key(&c.name) == key(&exam.subject);
        if courses.iter().any(same) || items.iter().any(|c| same(c) && c.exam == Some(exam.day)) {
            continue;
        }
        items.push(Course {
            name: exam.subject.clone(),
            exam: Some(exam.day),
            ..Course::default()
        });
    }
    items
}

/// Which day the list is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Range {
    /// Deadlines count from this day.
    pub day: i64,
    /// Exams after this day are only named at the end.
    pub until: Option<i64>,
    pub title: String,
}

/// `today` (also when empty), `tomorrow`, `this_week` or `YYYY-MM-DD`.
pub fn range(text: &str, today: i64) -> Result<Range, String> {
    let on = |day, until, title: &str| {
        Ok(Range {
            day,
            until,
            title: title.into(),
        })
    };
    let words = text.trim().to_lowercase().replace(['_', '-'], " ");
    match words.as_str() {
        "" | "today" => on(today, None, "today"),
        "tomorrow" => on(today + 1, None, "tomorrow"),
        // Weeks end on Sunday. Day 0 was a Thursday, so day 3 was a Sunday.
        "this week" => on(today, Some(today + (3 - today).rem_euclid(7)), "this week"),
        _ => {
            let text = text.trim();
            let day = (text.len() == 10).then(|| parse_date(text)).flatten();
            match day.ok_or("I can rank today, tomorrow, this week or a date like 2026-12-28.")? {
                day if day < today => Err(format!("{text} has already passed.")),
                day => on(day, None, text),
            }
        }
    }
}

/// The ranked list as text, one line per item.
pub fn render(items: Vec<Course>, range: &Range, today: i64) -> String {
    let (now, mut later): (Vec<Course>, Vec<Course>) = items
        .into_iter()
        .partition(|c| c.exam.is_none_or(|e| range.until.is_none_or(|u| e <= u)));
    later.sort_by(|a, b| {
        a.exam
            .cmp(&b.exam)
            .then_with(|| key(&a.name).cmp(&key(&b.name)))
    });
    let ranked = rank(now, range.day);
    let mut lines = Vec::new();
    if ranked.is_empty() {
        lines.push(if later.is_empty() {
            format!(
                "Nothing to rank for {}. Tell me about a course and its exam date first.",
                range.title
            )
        } else {
            format!("No exams left for {}.", range.title)
        });
    } else {
        lines.push(format!("Priorities for {}:", range.title));
    }
    for (i, c) in ranked.iter().take(SHOWN).enumerate() {
        lines.push(format!("{}. {}", i + 1, courses::describe(c, today)));
    }
    if ranked.len() > SHOWN {
        lines.push(format!("and {} more", ranked.len() - SHOWN));
    }
    if !later.is_empty() {
        let names: Vec<String> = later
            .iter()
            .take(SHOWN)
            .map(|c| {
                let day = c.exam.map(|d| date(d * 86_400)).unwrap_or_default();
                format!("{} ({day})", c.name)
            })
            .collect();
        let more = match later.len().saturating_sub(SHOWN) {
            0 => String::new(),
            n => format!(" and {n} more"),
        };
        lines.push(format!("After this week: {}{more}.", names.join(", ")));
    }
    lines.join("\n")
}

/// The `prioritize` skill, on the given files and day.
pub fn prioritize(
    courses_file: &Path,
    exams_file: &Path,
    range_text: &str,
    today: i64,
) -> Result<String, String> {
    let range = range(range_text, today)?;
    let (courses, bad_courses) = courses::parse(&courses::read(courses_file)?);
    let (exams, bad_exams) = planner::parse(&courses::read(exams_file)?);
    let mut out = render(merge(&courses, &exams, range.day), &range, today);
    // A slip in one line must not hide the rest, nor go unnoticed.
    let skipped: Vec<String> = bad_courses
        .iter()
        .map(|e| format!("courses.txt {e}"))
        .chain(bad_exams.iter().map(|e| format!("exams.txt {e}")))
        .collect();
    if let Some(first) = skipped.first() {
        out.push_str(&format!("\nSkipped: {first}"));
        if skipped.len() > 1 {
            out.push_str(&format!(" (and {} more)", skipped.len() - 1));
        }
        out.push('.');
    }
    Ok(out)
}

/// `prioritize` and `course_profile` from the app. `None`: another skill.
pub fn perform(skill: &str, args: &Value) -> Option<Result<String, String>> {
    let (courses_file, exams_file) = (courses::default_file(), planner::default_file());
    let today = courses::local_day(crate::limits::now());
    match skill {
        "prioritize" => Some(match &args["range"] {
            Value::Null => prioritize(&courses_file, &exams_file, "", today),
            Value::String(range) => prioritize(&courses_file, &exams_file, range, today),
            _ => Err("I can rank today, tomorrow, this week or a date like 2026-12-28.".into()),
        }),
        "course_profile" => Some(courses::profile(&courses_file, &exams_file, args, today)),
        _ => None,
    }
}

/// `fridayd priorities [today|tomorrow|this_week|YYYY-MM-DD]`.
pub fn run_cli(args: &[String], now: i64) -> Result<String, String> {
    prioritize(
        &courses::default_file(),
        &planner::default_file(),
        &args.join(" "),
        courses::local_day(now),
    )
    .map(|text| text + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> i64 {
        parse_date(text).unwrap()
    }

    /// Wednesday.
    fn today() -> i64 {
        day("2026-12-23")
    }

    fn names(items: &[Course]) -> Vec<&str> {
        items.iter().map(|c| c.name.as_str()).collect()
    }

    fn ranked(courses: &str) -> Vec<Course> {
        rank(courses::parse(courses).0, today())
    }

    fn list(courses: &str, exams: &str, range_text: &str) -> String {
        let r = range(range_text, today()).unwrap();
        let items = merge(&courses::parse(courses).0, &planner::parse(exams).0, r.day);
        render(items, &r, today())
    }

    #[test]
    fn each_reason_counts_in_its_order() {
        // Alike but for one detail each time.
        for (first, second) in [
            ("exam 2026-12-26", "exam 2026-12-30"),
            ("credits 4", "credits 2"),
            ("weight 50", "weight 20"),
            ("prepared 2", "prepared 8"),
            ("effort 9", "effort 1"),
            // An earlier reason beats a later one.
            ("exam 2026-12-26", "credits 4 | weight 100"),
            ("credits 4", "weight 100"),
            ("weight 100", "prepared 0"),
            ("prepared 0", "effort 20"),
        ] {
            let items = ranked(&format!("A | {second}\nB | {first}"));
            assert_eq!(names(&items), ["B", "A"], "{first} before {second}");
        }
    }

    #[test]
    fn today_then_tomorrow_then_the_rest() {
        let full = "credits 9 | weight 100 | prepared 0 | effort 40";
        let items = ranked(&format!(
            "None | {full}\nLater | exam 2026-12-25 | {full}\n\
             Tomorrow | exam 2026-12-24 | {full}\nToday | exam 2026-12-23"
        ));
        assert_eq!(names(&items), ["Today", "Tomorrow", "Later", "None"]);
        let bare = ranked(&format!(
            "Later | exam 2026-12-25 | {full}\nTomorrow | exam 2026-12-24"
        ));
        assert_eq!(names(&bare), ["Tomorrow", "Later"]);
    }

    #[test]
    fn ties_do_not_depend_on_the_order_in_the_file() {
        for text in ["b |\nA |\nc |", "c |\nb |\nA |"] {
            assert_eq!(names(&ranked(text)), ["A", "b", "c"]);
        }
        // Zero credits everywhere must not divide by zero.
        let zero = courses::parse("A | credits 0").0;
        assert_eq!(score(&zero[0], today(), 0.0), 0.0);
    }

    #[test]
    fn an_exam_in_both_files_is_listed_once() {
        let text = list(
            "Maths | credits 4 | weight 40 | prepared 3 | exam 2026-12-28 | effort 6",
            "2026-12-28 maths\n2026-12-28 Maths\n2026-12-24 Physics\n2026-12-24 physics\n2026-12-20 Old",
            "today",
        );
        assert_eq!(
            text,
            "Priorities for today:\n\
             1. Physics: exam tomorrow. Not set: credits, grade weight, preparedness, effort left.\n\
             2. Maths: exam in 5 days (2026-12-28), 4 credits, 40% of the grade, prepared 3/10, 6 hours left."
        );
    }

    #[test]
    fn dates_come_from_either_file() {
        let courses = courses::parse("Maths | credits 4\nArt | exam 2026-12-01\nLab |").0;
        let exams = planner::parse("2026-12-30 Maths\n2027-01-05 Maths").0;
        let items = merge(&courses, &exams, today());
        // Two papers, both with the course's credits; Art is over; Lab has no date.
        assert_eq!(names(&items), ["Maths", "Maths", "Lab"]);
        assert_eq!(items[1].exam, Some(day("2027-01-05")));
        assert_eq!(items[1].credits, Some(4.0));
        assert_eq!(items[2].exam, None);
    }

    #[test]
    fn ranges() {
        let exams = "2026-12-23 A\n2026-12-27 B\n2026-12-28 C";
        assert!(list("", exams, "").starts_with("Priorities for today:\n1. A: exam today."));
        assert!(
            list("", exams, "tomorrow").starts_with("Priorities for tomorrow:\n1. B: exam in 4")
        );
        assert!(list("", exams, "2026-12-28").contains("1. C"));
        let week = list("", exams, "this_week");
        assert!(week.contains("2. B") && !week.contains("3."), "{week}");
        assert!(week.ends_with("After this week: C (2026-12-28)."));
        // On a Sunday, this week is that day.
        let sunday = day("2026-12-27");
        assert_eq!(range("this week", sunday).unwrap().until, Some(sunday));
        for bad in [
            "2026-12-22",
            "2026-02-30",
            "next_week",
            "soon",
            "99999999999999999999-01-01",
        ] {
            assert!(range(bad, today()).is_err(), "{bad}");
        }
    }

    #[test]
    fn nothing_to_rank_and_long_lists() {
        assert!(list("", "", "today").starts_with("Nothing to rank for today."));
        assert!(
            list("", "2026-12-30 C", "this_week")
                .starts_with("No exams left for this week.\nAfter")
        );
        let many: String = (10..22).map(|i| format!("C{i} |\n")).collect();
        assert!(list(&many, "", "today").ends_with("and 2 more"));
    }

    #[test]
    fn a_slip_in_a_file_is_named_and_the_rest_ranked() {
        let dir = std::env::temp_dir().join(format!("friday-priorities-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (courses, exams) = (dir.join("courses.txt"), dir.join("exams.txt"));
        std::fs::write(&courses, "Maths | credits lots\n").unwrap();
        std::fs::write(&exams, "tomorrow Physics\n").unwrap();
        let text = prioritize(&courses, &exams, "today", today()).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(text.contains("1. Maths: no details yet."), "{text}");
        assert!(
            text.ends_with(
                "Skipped: courses.txt line 1: \"credits lots\" is not used (and 1 more)."
            )
        );
        assert!(
            prioritize(&courses, &exams, "today", today())
                .unwrap()
                .starts_with("Nothing to rank")
        );
    }

    #[test]
    fn only_these_two_skills() {
        assert_eq!(perform("set_volume", &serde_json::json!({})), None);
    }
}
