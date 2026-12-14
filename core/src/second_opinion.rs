// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Cross-AI second opinion: for important answers, Friday asks two AIs and
//! shows how much they agree and which points only one of them made. The
//! comparison is plain word overlap per sentence (no model needed), so it
//! is fast, local and predictable.

use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    /// 0–100: share of points the other answer also makes.
    pub agreement: u8,
    /// Points only the first AI made.
    pub only_first: Vec<String>,
    /// Points only the second AI made.
    pub only_second: Vec<String>,
}

/// Two points are "the same" when this share of their words overlap.
pub const SAME_POINT: f64 = 0.5;

const STOP: &[&str] = &[
    "the", "a", "an", "is", "are", "was", "be", "to", "of", "and", "or", "in", "on", "for", "it",
    "this", "that", "with", "as", "you", "your", "i", "we", "can", "should", "will",
];

fn words(sentence: &str) -> BTreeSet<String> {
    sentence
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !STOP.contains(w))
        .map(String::from)
        .collect()
}

/// Splits an answer into points: sentences and list items with 3+ content words.
pub fn points(answer: &str) -> Vec<String> {
    answer
        .split(['\n', '.', '!', '?', ';'])
        .map(|s| s.trim().trim_start_matches(['-', '*', '•']).trim())
        .filter(|s| words(s).len() >= 3)
        .map(String::from)
        .collect()
}

fn similar(a: &BTreeSet<String>, b: &BTreeSet<String>) -> bool {
    let shared = a.intersection(b).count() as f64;
    let smaller = a.len().min(b.len()) as f64;
    smaller > 0.0 && shared / smaller >= SAME_POINT
}

pub fn compare(first: &str, second: &str) -> Comparison {
    let a: Vec<(String, BTreeSet<String>)> = points(first)
        .into_iter()
        .map(|p| {
            let w = words(&p);
            (p, w)
        })
        .collect();
    let b: Vec<(String, BTreeSet<String>)> = points(second)
        .into_iter()
        .map(|p| {
            let w = words(&p);
            (p, w)
        })
        .collect();
    let only =
        |xs: &[(String, BTreeSet<String>)], ys: &[(String, BTreeSet<String>)]| -> Vec<String> {
            xs.iter()
                .filter(|(_, w)| !ys.iter().any(|(_, v)| similar(w, v)))
                .map(|(p, _)| p.clone())
                .collect()
        };
    let only_first = only(&a, &b);
    let only_second = only(&b, &a);
    let total = a.len() + b.len();
    let shared = total - only_first.len() - only_second.len();
    let agreement = if total == 0 {
        100
    } else {
        (100.0 * shared as f64 / total as f64).round() as u8
    };
    Comparison {
        agreement,
        only_first,
        only_second,
    }
}

/// The text shown to you.
pub fn render(first_agent: &str, second_agent: &str, c: &Comparison) -> String {
    let mut out = format!(
        "{first_agent} and {second_agent} agree on {}% of points.\n",
        c.agreement
    );
    if !c.only_first.is_empty() {
        out.push_str(&format!("Only {first_agent}:\n"));
        c.only_first
            .iter()
            .for_each(|p| out.push_str(&format!("  - {p}\n")));
    }
    if !c.only_second.is_empty() {
        out.push_str(&format!("Only {second_agent}:\n"));
        c.only_second
            .iter()
            .for_each(|p| out.push_str(&format!("  - {p}\n")));
    }
    if c.agreement < 50 {
        out.push_str("They disagree a lot: check this before relying on it.\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_answer_in_other_words_agrees() {
        let a = "Use Tailscale to reach the laptop securely. Run Caddy as the reverse proxy.";
        let b = "Run Caddy as a reverse proxy on the laptop.\nUse Tailscale so you reach the laptop securely.";
        let c = compare(a, b);
        assert_eq!(c.agreement, 100, "{c:?}");
        assert!(c.only_first.is_empty() && c.only_second.is_empty());
    }

    #[test]
    fn finds_points_only_one_made() {
        let a = "The MacBook Air has great battery life. It costs about 1 lakh rupees. It has no fan so it stays silent.";
        let b = "The MacBook Air has great battery life overall. The Dell XPS has a better keyboard for coding.";
        let c = compare(a, b);
        assert_eq!(c.only_first.len(), 2);
        assert_eq!(
            c.only_second,
            vec!["The Dell XPS has a better keyboard for coding"]
        );
        assert_eq!(c.agreement, 40);
        let text = render("Claude Code", "Gemini CLI", &c);
        assert!(text.starts_with("Claude Code and Gemini CLI agree on 40% of points.\n"));
        assert!(
            text.contains("Only Gemini CLI:\n  - The Dell XPS has a better keyboard for coding\n")
        );
        assert!(text.ends_with("They disagree a lot: check this before relying on it.\n"));
    }

    #[test]
    fn list_items_are_points_and_tiny_fragments_are_not() {
        assert_eq!(
            points("- Install Ollama first\n- ok\n* Pull the qwen model"),
            vec!["Install Ollama first", "Pull the qwen model"]
        );
        assert_eq!(compare("", "").agreement, 100);
    }
}
