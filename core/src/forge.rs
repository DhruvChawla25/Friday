// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Prompt Forge: turns a one-line request into a complete brief for an agent.
//! Playbooks live in `ai/playbooks/*.md`: a small YAML header (triggers,
//! agents, approvals, fields with a question and a default) and a template
//! with `{{fields}}`. See `docs/FRIDAY_AI_DESIGN.md` §7.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: String,
    pub question: String,
    pub default: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Playbook {
    pub id: String,
    pub triggers: Vec<String>,
    pub default_agent: Option<String>,
    pub fallback_agents: Vec<String>,
    pub needs_approval: Vec<String>,
    pub fields: Vec<Field>,
    /// The whole body after the header (sections 1, 2, 3, …).
    pub body: String,
}

impl Playbook {
    /// The text under the "Brief sent to the agent" heading (the template).
    pub fn template(&self) -> &str {
        section(&self.body, "brief").unwrap_or(&self.body)
    }
}

/// A filled brief.
#[derive(Debug, Clone, PartialEq)]
pub struct Brief {
    pub playbook: String,
    pub prompt: String,
    /// Fields Friday could not read from the request; their defaults were used.
    pub missing: Vec<Field>,
    pub needs_approval: Vec<String>,
    pub agent: Option<String>,
}

/// Where playbooks are read from: `$FRIDAY_PLAYBOOKS`, else `ai/playbooks`
/// next to the binary's source tree when developing.
pub fn default_dir() -> PathBuf {
    std::env::var_os("FRIDAY_PLAYBOOKS")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../ai/playbooks"))
}

/// Reads every `*.md` playbook in `dir`, sorted by id. Files that do not parse
/// are skipped (and named in the error list).
pub fn load_dir(dir: &Path) -> (Vec<Playbook>, Vec<String>) {
    let mut books = Vec::new();
    let mut errors = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (books, vec![format!("cannot read {}", dir.display())]);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "md") {
            match std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|t| parse(&t))
            {
                Ok(b) => books.push(b),
                Err(e) => errors.push(format!("{}: {e}", path.display())),
            }
        }
    }
    books.sort_by(|a, b| a.id.cmp(&b.id));
    (books, errors)
}

/// Parses one playbook file.
pub fn parse(text: &str) -> Result<Playbook, String> {
    let rest = text.strip_prefix("---\n").ok_or("missing the --- header")?;
    let end = rest.find("\n---").ok_or("header is not closed with ---")?;
    let header = &rest[..end];
    let body = rest[end + 4..].trim_start_matches('\n').to_string();
    let mut scalars = BTreeMap::new();
    let mut fields = Vec::new();
    let mut in_fields = false;
    for line in header.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            if !in_fields {
                return Err(format!("unexpected indented line: {line}"));
            }
            let (name, value) = line
                .trim()
                .split_once(':')
                .ok_or("field needs name: value")?;
            let (question, default) = value
                .split_once('→')
                .ok_or_else(|| format!("field {name} needs 'question → default'"))?;
            fields.push(Field {
                name: name.trim().to_string(),
                question: question.trim().to_string(),
                default: default.trim().to_string(),
            });
            continue;
        }
        let (key, value) = line.split_once(':').ok_or("header line needs key: value")?;
        in_fields = key.trim() == "fields" && value.trim().is_empty();
        if !in_fields {
            scalars.insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    let id = scalars
        .get("playbook")
        .filter(|s| !s.is_empty())
        .ok_or("header needs playbook: <id>")?
        .clone();
    let list = |k: &str| scalars.get(k).map(|v| parse_list(v)).unwrap_or_default();
    let book = Playbook {
        id,
        triggers: list("triggers")
            .into_iter()
            .map(|t| t.to_lowercase())
            .collect(),
        default_agent: scalars
            .get("default_agent")
            .cloned()
            .filter(|s| !s.is_empty()),
        fallback_agents: list("fallback_agents"),
        needs_approval: list("needs_approval"),
        fields,
        body,
    };
    if book.triggers.is_empty() {
        return Err("header needs at least one trigger".into());
    }
    for name in placeholders(book.template()) {
        if !book.fields.iter().any(|f| f.name == name) {
            return Err(format!(
                "template uses {{{{{name}}}}} but no field defines it"
            ));
        }
    }
    Ok(book)
}

/// `[a, "b c", d]` → `["a", "b c", "d"]`.
fn parse_list(value: &str) -> Vec<String> {
    value
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// The `{{name}}` placeholders in a template, in order, without repeats.
pub fn placeholders(template: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else { break };
        let name = after[..end].trim().to_string();
        if !names.contains(&name) {
            names.push(name);
        }
        rest = &after[end + 2..];
    }
    names
}

/// The body of the first `## …` section whose heading contains `word`.
fn section<'a>(body: &'a str, word: &str) -> Option<&'a str> {
    let mut start = None;
    let mut offset = 0;
    for line in body.split_inclusive('\n') {
        if line.starts_with("## ") {
            if let Some(s) = start {
                return Some(body[s..offset].trim());
            }
            if line.to_lowercase().contains(word) {
                start = Some(offset + line.len());
            }
        }
        offset += line.len();
    }
    start.map(|s| body[s..].trim())
}

/// How well a request matches a playbook (0 = not at all). Longer trigger
/// phrases count more, so "landing page" beats "page".
pub fn match_score(book: &Playbook, request: &str) -> usize {
    let text = format!(" {} ", request.to_lowercase());
    book.triggers
        .iter()
        .filter(|t| contains_word(&text, t))
        .map(|t| t.chars().count())
        .sum()
}

fn contains_word(text: &str, phrase: &str) -> bool {
    text.match_indices(phrase).any(|(i, _)| {
        let before = text[..i].chars().next_back();
        let after = text[i + phrase.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

/// The best matching playbook, if any matches.
pub fn find<'a>(books: &'a [Playbook], request: &str) -> Option<&'a Playbook> {
    books
        .iter()
        .map(|b| (match_score(b, request), b))
        .filter(|(s, _)| *s > 0)
        .max_by_key(|(s, _)| *s)
        .map(|(_, b)| b)
}

/// Values Friday can read straight from the request.
pub fn extract(request: &str) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    let lower = request.to_lowercase();
    let clean = |s: &str| {
        s.trim()
            .trim_end_matches(['.', '!', '?'])
            .trim_matches('"')
            .trim()
            .to_string()
    };
    for key in [" called ", " named "] {
        if let Some(i) = lower.find(key) {
            let rest = &request[i + key.len()..];
            let end = rest.find([',', '.']).unwrap_or(rest.len());
            found.insert("name".into(), clean(&rest[..end]));
        }
    }
    for key in [" for a ", " for an ", " for my ", " for the ", " for "] {
        if let Some(i) = lower.find(key) {
            let rest = &request[i + key.len()..];
            let end = [" called ", " named ", " with ", ",", "."]
                .iter()
                .filter_map(|stop| rest.to_lowercase().find(stop))
                .min()
                .unwrap_or(rest.len());
            let kind = clean(&rest[..end]);
            if !kind.is_empty() {
                found.insert("kind".into(), kind);
            }
            break;
        }
    }
    for key in [" with pages ", " pages: ", " with a ", " with "] {
        if let Some(i) = lower.find(key) {
            let rest = &request[i + key.len()..];
            if key.contains("pages") || rest.to_lowercase().contains("page") {
                let list = clean(rest.trim_end_matches(" pages").trim_end_matches(" page"));
                found.insert("pages".into(), list);
            }
            break;
        }
    }
    found
}

/// Fills the playbook's template from the request. Anything not in the
/// request takes the field's default and is listed in `missing`.
pub fn forge(book: &Playbook, request: &str) -> Brief {
    let values = extract(request);
    let mut prompt = book.template().to_string();
    let mut missing = Vec::new();
    for field in &book.fields {
        let value = match values.get(&field.name).filter(|v| !v.is_empty()) {
            Some(v) => v.clone(),
            None => {
                missing.push(field.clone());
                field.default.clone()
            }
        };
        prompt = prompt.replace(&format!("{{{{{}}}}}", field.name), &value);
    }
    let prompt = format!("Request: {}\n\n{}", request.trim(), prompt);
    Brief {
        playbook: book.id.clone(),
        prompt,
        missing,
        needs_approval: book.needs_approval.clone(),
        agent: book.default_agent.clone(),
    }
}

/// Adds a project-memory section (already labelled untrusted by
/// `memory::brief_section`) to the end of a brief. Empty text changes nothing.
pub fn attach_memory(brief: &mut Brief, section: &str) {
    if !section.is_empty() {
        brief.prompt = format!("{}\n\n{}", brief.prompt.trim_end(), section.trim_end());
    }
}

/// Text for `fridayd forge`: the brief, then the defaults that were used.
pub fn render(brief: &Brief) -> String {
    let mut out = format!("Playbook: {}\n\n{}\n", brief.playbook, brief.prompt);
    if !brief.missing.is_empty() {
        out.push_str(
            "\nNot in your request, so Friday used defaults (tell Friday to change any):\n",
        );
        for f in &brief.missing {
            out.push_str(&format!("- {}: {}\n", f.question, f.default));
        }
    }
    if !brief.needs_approval.is_empty() {
        out.push_str(&format!(
            "\nWill ask you before: {}\n",
            brief.needs_approval.join(", ")
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_books() -> Vec<Playbook> {
        let (books, errors) = load_dir(&default_dir());
        assert!(errors.is_empty(), "{errors:?}");
        books
    }

    fn website() -> Playbook {
        repo_books()
            .into_iter()
            .find(|b| b.id == "website")
            .unwrap()
    }

    #[test]
    fn memory_is_appended_only_when_present() {
        let mut b = Brief {
            playbook: "x".into(),
            prompt: "Request: hi".into(),
            missing: vec![],
            needs_approval: vec![],
            agent: None,
        };
        attach_memory(&mut b, "");
        assert_eq!(b.prompt, "Request: hi");
        attach_memory(&mut b, "## Project notes\n- a\n");
        assert_eq!(b.prompt, "Request: hi\n\n## Project notes\n- a");
    }

    #[test]
    fn website_playbook_parses() {
        let b = website();
        assert!(b.triggers.contains(&"landing page".to_string()));
        assert_eq!(b.default_agent.as_deref(), Some("claude-code"));
        assert_eq!(b.fallback_agents, vec!["opencode", "qwen-code"]);
        assert!(b.needs_approval.contains(&"deploy".to_string()));
        let names: Vec<&str> = b.fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, vec!["name", "kind", "pages", "colors"]);
        assert!(
            b.template()
                .starts_with("Build a production-quality website")
        );
        assert!(!b.template().contains("## 3"));
    }

    #[test]
    fn coffee_shop_produces_the_full_brief() {
        let books = repo_books();
        let request = "build me a website for a coffee shop";
        let book = find(&books, request).expect("a playbook matches");
        assert_eq!(book.id, "website");
        let brief = forge(book, request);
        assert!(!brief.prompt.contains("{{"), "{}", brief.prompt);
        assert!(brief.prompt.contains("(coffee shop)"));
        assert!(brief.prompt.contains("Home, Menu/Services, About, Contact"));
        assert!(brief.prompt.contains("**Done means:**"));
        assert!(brief.prompt.contains("Lighthouse"));
        let missing: Vec<&str> = brief.missing.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(missing, vec!["name", "pages", "colors"]);
        let text = render(&brief);
        assert!(text.contains("- Name of the business or project: Your Business"));
        assert!(text.contains("Will ask you before: deploy"));
    }

    #[test]
    fn name_and_pages_come_from_the_request() {
        let v = extract(
            "Make a site for my bakery called Sweet Crumbs, with Home, Cakes and Contact pages",
        );
        assert_eq!(v["kind"], "bakery");
        assert_eq!(v["name"], "Sweet Crumbs");
        assert_eq!(v["pages"], "Home, Cakes and Contact");
    }

    #[test]
    fn matching_uses_whole_words_and_prefers_longer_triggers() {
        let b = website();
        assert_eq!(match_score(&b, "what's on the menu?"), 0);
        assert_eq!(match_score(&b, "insite reports"), 0);
        assert!(match_score(&b, "a landing page") > match_score(&b, "a site"));
        assert!(match_score(&b, "मेरे लिए वेबसाइट बनाओ") > 0);
        assert!(find(&repo_books(), "what time is it").is_none());
    }

    #[test]
    fn bad_playbooks_are_rejected() {
        assert!(parse("no header").is_err());
        assert!(
            parse("---\nplaybook: x\n---\nbody").is_err(),
            "needs triggers"
        );
        let undefined = "---\nplaybook: x\ntriggers: [x]\n---\n## 2. Brief\nHi {{who}}";
        assert!(parse(undefined).unwrap_err().contains("{{who}}"));
        let ok = "---\nplaybook: x\ntriggers: [x]\nfields:\n  who: Who? → you\n---\n## 2. Brief\nHi {{who}}\n## 3. Later\nno";
        let b = parse(ok).unwrap();
        assert_eq!(b.template(), "Hi {{who}}");
        assert_eq!(forge(&b, "x").prompt, "Request: x\n\nHi you");
    }

    #[test]
    fn requests_pick_the_right_playbook() {
        let books = repo_books();
        let cases = [
            ("build me a website for a coffee shop", "website"),
            ("fix the crash when I log in", "bugfix"),
            ("the export button is not working in my app", "bugfix"),
            ("add a dark mode toggle to my app", "coding"),
            ("refactor the payment function", "coding"),
            ("research the best laptops and compare them", "research"),
            ("deploy my site to vercel", "deploy"),
            ("put it online on my arch laptop over tailscale", "deploy"),
        ];
        for (request, id) in cases {
            assert_eq!(
                find(&books, request).map(|b| b.id.as_str()),
                Some(id),
                "{request}"
            );
        }
    }

    #[test]
    fn every_repo_playbook_fills_completely() {
        for book in repo_books() {
            let brief = forge(&book, "do the thing for a test project");
            assert!(
                !brief.prompt.contains("{{"),
                "{}: {}",
                book.id,
                brief.prompt
            );
            assert!(brief.prompt.contains("**Done means:**"), "{}", book.id);
            assert!(book.default_agent.is_some(), "{}", book.id);
        }
    }

    #[test]
    fn placeholders_are_unique_and_ordered() {
        assert_eq!(
            placeholders("{{a}} {{b}} {{a}} {{ c }}"),
            vec!["a", "b", "c"]
        );
    }
}
