// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Engineering notes (T43): short checklists in `ai/knowledge/notes/*.md`
//! that Prompt Forge adds to a brief when the request mentions their topic.
//! At most two notes, with a size cap, because small local models read these
//! briefs too. The format is described in `ai/knowledge/README.md`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Notes added to one brief.
pub const MAX_NOTES: usize = 2;
/// Words in one note's text. Longer notes are refused when loading.
pub const MAX_WORDS: usize = 250;
/// Characters in the whole section added to a brief.
pub const SECTION_CAP: usize = 3_800;

const HEADING: &str = "## Engineering notes (background)\n\
    General advice picked by topic. The request, the brief above and the \
    project's own rules win where they differ; skip what does not apply.\n";
const CUT: &str = "- … (rest left out, size cap)\n";

#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub id: String,
    pub topic: String,
    /// Lowercase words or phrases; a plural "s" in the request also matches.
    pub triggers: Vec<String>,
    /// Which part of the roadmap the note covers.
    pub roadmap: String,
    pub body: String,
}

/// Where notes are read from: `$FRIDAY_KNOWLEDGE`, else `ai/knowledge/notes`
/// next to the binary's source tree, like the playbooks.
pub fn default_dir() -> PathBuf {
    std::env::var_os("FRIDAY_KNOWLEDGE")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../ai/knowledge/notes"))
}

/// Reads every `*.md` note in `dir`, sorted by id. Files that do not parse
/// are skipped and named in the error list.
pub fn load_dir(dir: &Path) -> (Vec<Note>, Vec<String>) {
    let mut notes = Vec::new();
    let mut errors = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (notes, vec![format!("cannot read {}", dir.display())]);
    };
    for path in entries.flatten().map(|e| e.path()) {
        if path.extension().is_some_and(|e| e == "md") {
            match std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|t| parse(&t))
            {
                Ok(n) => notes.push(n),
                Err(e) => errors.push(format!("{}: {e}", path.display())),
            }
        }
    }
    notes.sort_by(|a, b| a.id.cmp(&b.id));
    errors.sort();
    (notes, errors)
}

/// Parses one note: a `---` header with `note`, `topic`, `triggers` and
/// `roadmap`, then the text.
pub fn parse(text: &str) -> Result<Note, String> {
    let rest = text.strip_prefix("---\n").ok_or("missing the --- header")?;
    let (header, body) = rest
        .split_once("\n---\n")
        .ok_or("header is not closed with ---")?;
    let mut values = BTreeMap::new();
    for line in header.lines().filter(|l| !l.trim().is_empty()) {
        let (key, value) = line.split_once(':').ok_or("header line needs key: value")?;
        values.insert(key.trim(), value.trim());
    }
    let get = |key: &str| {
        values
            .get(key)
            .filter(|v| !v.is_empty())
            .map(|v| v.to_string())
            .ok_or_else(|| format!("header needs {key}:"))
    };
    let triggers: Vec<String> = get("triggers")?
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(|t| normalise(t.trim().trim_matches('"')))
        .filter(|t| !t.is_empty())
        .collect();
    if triggers.is_empty() {
        return Err("header needs at least one trigger".into());
    }
    let body = body.trim().to_string();
    let words = word_count(&body);
    if words == 0 {
        return Err("the note is empty".into());
    }
    if words > MAX_WORDS {
        return Err(format!("{words} words, the limit is {MAX_WORDS}"));
    }
    Ok(Note {
        id: get("note")?,
        topic: get("topic")?,
        triggers,
        roadmap: get("roadmap")?,
        body,
    })
}

/// Words with a letter or digit in them, so list dashes do not count.
fn word_count(text: &str) -> usize {
    text.split_whitespace()
        .filter(|w| w.contains(char::is_alphanumeric))
        .count()
}

/// Lowercase with single spaces.
fn normalise(text: &str) -> String {
    text.to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether `text` holds `phrase` as whole words, allowing a plural "s".
fn mentions(text: &str, phrase: &str) -> bool {
    text.match_indices(phrase).any(|(i, _)| {
        let before = text[..i].chars().next_back();
        let after = &text[i + phrase.len()..];
        let ends = |s: &str| !s.starts_with(char::is_alphanumeric);
        !before.is_some_and(char::is_alphanumeric)
            && (ends(after) || after.strip_prefix('s').is_some_and(ends))
    })
}

/// The note's triggers found in the request.
fn hits<'a>(note: &'a Note, request: &str) -> Vec<&'a str> {
    let text = normalise(request);
    note.triggers
        .iter()
        .filter(|t| mentions(&text, t))
        .map(String::as_str)
        .collect()
}

/// Why a request gets no notes whatever its words, or `None` when it may.
pub fn skip_reason(request: &str) -> Option<&'static str> {
    if crate::pipeline::classify(request).private {
        return Some("the request is private");
    }
    is_tiny(request).then_some("the request is too small to need them")
}

/// A couple of words, a short factual question, or a short "open …" command.
/// "Why" and "how" questions are usually real work, so they are not tiny.
fn is_tiny(request: &str) -> bool {
    const QUESTION: [&str; 16] = [
        "what", "what's", "what’s", "whats", "who", "when", "where", "which", "is", "are", "was",
        "does", "did", "has", "define", "explain",
    ];
    const COMMAND: [&str; 7] = ["open", "launch", "show", "close", "quit", "play", "turn"];
    let text = normalise(request);
    let words = word_count(&text);
    let first = text.split(' ').next().unwrap_or_default();
    words < 3
        || (words <= 10 && QUESTION.contains(&first))
        || (words <= 5 && COMMAND.contains(&first))
}

/// The best notes for a request, at most [`MAX_NOTES`]. Longer triggers count
/// more, as in Prompt Forge; ties go by id, so the answer never varies.
pub fn find<'a>(notes: &'a [Note], request: &str) -> Vec<&'a Note> {
    if skip_reason(request).is_some() {
        return Vec::new();
    }
    let mut scored: Vec<(usize, &Note)> = notes
        .iter()
        .map(|n| (hits(n, request).iter().map(|t| t.chars().count()).sum(), n))
        .filter(|(score, _)| *score > 0)
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    scored.into_iter().take(MAX_NOTES).map(|(_, n)| n).collect()
}

/// The section for a brief, never longer than `cap` characters. It is cut at
/// a line, and says so. Empty when there is nothing to add or no room.
pub fn brief_section(notes: &[&Note], cap: usize) -> String {
    let len = |s: &str| s.chars().count();
    if notes.is_empty() {
        return String::new();
    }
    let text: String = notes
        .iter()
        .map(|n| format!("\n### {}\n{}\n", n.topic, n.body))
        .collect();
    if len(HEADING) + len(&text) <= cap {
        return format!("{HEADING}{text}");
    }
    let mut out = String::from(HEADING);
    let mut has_text = false;
    for line in text.split_inclusive('\n') {
        if len(&out) + len(line) + len(CUT) > cap {
            break;
        }
        out.push_str(line);
        has_text |= line.starts_with("- ");
    }
    if !has_text {
        return String::new();
    }
    out + CUT
}

/// `prompt` with the matching notes at its end, or unchanged when none match.
/// Notes are an extra: a missing folder never stops a brief.
pub fn with_notes(prompt: &str, dir: &Path, request: &str) -> String {
    let (notes, _) = load_dir(dir);
    let section = brief_section(&find(&notes, request), SECTION_CAP);
    if section.is_empty() {
        prompt.to_string()
    } else {
        format!("{}\n\n{}", prompt.trim_end(), section.trim_end())
    }
}

/// `fridayd knowledge "<request>"`: which notes match and what is added.
/// Without a request, lists every note.
pub fn run_cli(dir: &Path, request: &str) -> String {
    let (notes, errors) = load_dir(dir);
    let mut out: String = errors
        .iter()
        .map(|e| format!("skipped note {e}\n"))
        .collect();
    if request.trim().is_empty() {
        for n in &notes {
            out.push_str(&format!("{:<20} {} ({})\n", n.id, n.topic, n.roadmap));
        }
        return out;
    }
    let found = find(&notes, request);
    if found.is_empty() {
        let why = skip_reason(request).unwrap_or("nothing in it matches a topic");
        out.push_str(&format!("No notes: {why}.\n"));
        return out;
    }
    for n in &found {
        out.push_str(&format!(
            "{} (matched: {})\n",
            n.id,
            hits(n, request).join(", ")
        ));
    }
    out.push_str(&format!("\n{}", brief_section(&found, SECTION_CAP)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn repo_notes() -> Vec<Note> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ai/knowledge/notes");
        let (notes, errors) = load_dir(&dir);
        assert!(errors.is_empty(), "{errors:?}");
        notes
    }

    fn note(id: &str, triggers: &str, body: &str) -> Note {
        parse(&format!(
            "---\nnote: {id}\ntopic: About {id}\ntriggers: [{triggers}]\nroadmap: Part 1\n---\n{body}\n"
        ))
        .unwrap()
    }

    fn ids(notes: &[Note], request: &str) -> Vec<String> {
        find(notes, request).iter().map(|n| n.id.clone()).collect()
    }

    #[test]
    fn parses_header_and_text() {
        let n = note("api", r#""REST  API", endpoint"#, "**Checks**\n- one");
        assert_eq!(n.id, "api");
        assert_eq!(n.topic, "About api");
        assert_eq!(n.triggers, vec!["rest api", "endpoint"]);
        assert_eq!(n.roadmap, "Part 1");
        assert_eq!(n.body, "**Checks**\n- one");
    }

    #[test]
    fn bad_notes_are_refused() {
        let head = "---\nnote: x\ntopic: X\ntriggers: [x]\nroadmap: Part 1\n---\n";
        assert!(parse(&format!("{head}- text")).is_ok());
        assert!(parse("no header").is_err());
        assert!(parse("---\nnote: x\n").unwrap_err().contains("not closed"));
        assert!(parse(head).unwrap_err().contains("empty"));
        for key in ["note", "topic", "triggers", "roadmap"] {
            let without: String = head
                .split_inclusive('\n')
                .filter(|l| !l.starts_with(key))
                .collect();
            assert!(
                parse(&format!("{without}- text"))
                    .unwrap_err()
                    .contains(key)
            );
        }
        assert!(parse(&head.replace("[x]", "[ , ]")).is_err());
        let full = "- word ".repeat(MAX_WORDS);
        assert!(parse(&format!("{head}{full}")).is_ok());
        let e = parse(&format!("{head}{full}more")).unwrap_err();
        assert!(e.contains("the limit is"), "{e}");
    }

    #[test]
    fn a_broken_file_is_named_and_the_rest_load() {
        let dir = std::env::temp_dir().join(format!("friday-knowledge-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = "---\nnote: git\ntopic: Git\ntriggers: [rebase]\nroadmap: Part 3\n---\n- text\n";
        std::fs::write(dir.join("git.md"), good).unwrap();
        std::fs::write(dir.join("bad.md"), "nothing").unwrap();
        std::fs::write(dir.join("ignored.txt"), "nothing").unwrap();
        let (notes, errors) = load_dir(&dir);
        let shown = run_cli(&dir, "help me rebase this work");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(notes.len(), 1);
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("bad.md"));
        assert!(shown.contains("skipped note") && shown.contains("git (matched: rebase)"));
    }

    #[test]
    fn matches_whole_words_and_plurals_best_first() {
        let notes = [
            note("api", "api", "- a"),
            note("sql", "slow query, index", "- b"),
            note("test", "test", "- c"),
        ];
        assert_eq!(ids(&notes, "write TESTS for the parser"), vec!["test"]);
        assert!(ids(&notes, "enter the latest capital contest").is_empty());
        assert_eq!(
            ids(&notes, "test the api and fix its slow  query"),
            vec!["sql", "test"],
            "two at most, the strongest first"
        );
        let tie = [note("b", "beta", "- b"), note("a", "alfa", "- a")];
        assert_eq!(ids(&tie, "use beta with alfa"), vec!["a", "b"]);
    }

    #[test]
    fn private_and_tiny_requests_get_no_notes() {
        let notes = repo_notes();
        for request in [
            "build a database for my private diary",
            "write a script that tests my bank statements",
            "what is a database index?",
            "What's a JWT?",
            "is my server up?",
            "docker",
            "fix bug",
            "open github in the browser",
            "",
        ] {
            assert!(skip_reason(request).is_some(), "{request}");
            assert!(find(&notes, request).is_empty(), "{request}");
        }
        for request in [
            "why is my api so slow",
            "add login to my app",
            "what would it take to move our sqlite database over to postgres without downtime",
        ] {
            assert!(!find(&notes, request).is_empty(), "{request}");
        }
    }

    #[test]
    fn section_respects_its_cap() {
        let a = note("a", "alfa", &"- one line of advice\n".repeat(20));
        let b = note("b", "beta", "- last");
        let all = brief_section(&[&a, &b], 10_000);
        assert!(all.starts_with("## Engineering notes") && all.ends_with("- last\n"));
        assert!(!all.contains("left out"));
        let exact = all.chars().count();
        assert_eq!(brief_section(&[&a, &b], exact), all);
        for cap in 0..exact {
            let s = brief_section(&[&a, &b], cap);
            assert!(s.chars().count() <= cap, "{cap}: {}", s.chars().count());
            assert!(s.is_empty() || s.ends_with(CUT), "{cap}");
        }
        assert_eq!(brief_section(&[], 10_000), "");
    }

    #[test]
    fn notes_reach_the_forged_brief() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ai/knowledge/notes");
        let request = "fix the crash when people log in";
        let (books, _) = crate::forge::load_dir(&crate::forge::default_dir());
        let book = crate::forge::find(&books, request).unwrap();
        let brief = crate::forge::forge(book, request).prompt;
        let full = with_notes(&brief, &dir, request);
        assert!(full.starts_with(brief.trim_end()));
        assert!(full.contains("## Engineering notes (background)"));
        assert!(full.contains("### Finding the real cause of a bug"));
        assert!(full.contains("### Sign-in, sessions and permissions"));
        assert_eq!(with_notes("Hi", &dir, "sort my private api files"), "Hi");
        assert_eq!(with_notes("Hi", Path::new("/nowhere"), request), "Hi");
    }

    #[test]
    fn everyday_requests_find_the_right_notes() {
        let notes = repo_notes();
        for (request, first) in [
            ("build me a website with a contact form", "ui-accessibility"),
            ("add a REST endpoint for orders", "api-design"),
            ("add a login page with google oauth", "auth"),
            ("write a migration for the users schema", "database-design"),
            ("why are there so many slow queries", "sql-performance"),
            ("speed up my postgres queries", "sql-performance"),
            ("check my site for xss and csrf holes", "web-security"),
            ("add unit tests for the parser", "testing"),
            ("resolve the merge conflict on my branch", "git-workflow"),
            ("set up github actions with a linter", "ci"),
            ("write a dockerfile for this project", "containers"),
            (
                "run it as a systemd service on the arch laptop",
                "linux-server",
            ),
            ("deploy my site behind caddy", "deployment"),
            (
                "make a nightly backup and test the restore",
                "backups-monitoring",
            ),
            ("improve the lighthouse score of my page", "web-performance"),
            ("the export button is not working in my app", "debugging"),
            ("make a react component for the menu", "frontend-react"),
        ] {
            assert_eq!(
                ids(&notes, request).first().map(String::as_str),
                Some(first),
                "{request}"
            );
        }
    }

    #[test]
    fn every_repo_note_is_sound() {
        let notes = repo_notes();
        assert!(notes.len() >= 12);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ai/knowledge");
        let readme = std::fs::read_to_string(root.join("README.md")).unwrap();
        let mut seen = BTreeSet::new();
        for n in &notes {
            assert!(root.join(format!("notes/{}.md", n.id)).exists(), "{}", n.id);
            assert!(readme.contains(&format!("`{}`", n.id)), "{}", n.id);
            for part in ["**Decide**", "**Defaults**", "**Pitfalls**", "**Checks**"] {
                assert!(n.body.contains(part), "{} needs {part}", n.id);
            }
            assert!(!crate::redact::looks_secret(&n.body), "{}", n.id);
            for t in &n.triggers {
                // "test" already matches "tests", so both would be a repeat.
                assert!(
                    seen.insert(t.trim_end_matches('s').to_string()),
                    "{}: trigger {t} is used twice",
                    n.id
                );
                assert!(
                    !crate::pipeline::classify(t).private,
                    "{}: {t} marks a request private, so it can never match",
                    n.id
                );
            }
        }
        // Any two notes fit whole, so a repo note is never cut.
        for a in &notes {
            for b in notes.iter().filter(|b| b.id != a.id) {
                let s = brief_section(&[a, b], SECTION_CAP);
                assert!(!s.contains("left out"), "{} + {}", a.id, b.id);
            }
        }
    }
}
