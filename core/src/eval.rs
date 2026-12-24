// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! `fridayd eval ai/eval/phrases.jsonl`: scores the Friday brain on known
//! phrases (English, Hindi, Hinglish). A phrase passes when the intent matches
//! and, where the phrase names them, the skill and task type match too.

use crate::brain::Intent;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
pub struct Phrase {
    pub text: String,
    pub lang: String,
    pub intent: String,
    pub skill: Option<String>,
    pub task_type: Option<String>,
}

/// `ai/eval/phrases.jsonl` from `$FRIDAY_AI_DIR` or the source tree.
pub fn default_path() -> PathBuf {
    std::env::var_os("FRIDAY_AI_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../ai"))
        .join("eval/phrases.jsonl")
}

pub fn load(path: &Path) -> Result<Vec<Phrase>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    text.lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, l)| serde_json::from_str(l).map_err(|e| format!("line {}: {e}", i + 1)))
        .collect()
}

/// Why a phrase passed or failed.
pub fn check(phrase: &Phrase, got: &Intent) -> Result<(), String> {
    if got.intent != phrase.intent {
        return Err(format!(
            "intent {} (expected {})",
            got.intent, phrase.intent
        ));
    }
    if let Some(skill) = &phrase.skill
        && got.skill.as_ref() != Some(skill)
    {
        return Err(format!("skill {:?} (expected {skill})", got.skill));
    }
    if let Some(task) = &phrase.task_type
        && got.task_type.as_ref() != Some(task)
    {
        return Err(format!("task type {:?} (expected {task})", got.task_type));
    }
    Ok(())
}

#[derive(Debug, Default)]
pub struct Score {
    pub total: usize,
    pub passed: usize,
    /// (lang, passed, total)
    pub by_lang: BTreeMap<String, (usize, usize)>,
    /// Up to 10 failures: text and reason.
    pub failures: Vec<(String, String)>,
}

impl Score {
    pub fn percent(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            100.0 * self.passed as f64 / self.total as f64
        }
    }

    pub fn report(&self, model: &str) -> String {
        let mut out = format!(
            "Model {model}: {}/{} passed ({:.0}%)\n",
            self.passed,
            self.total,
            self.percent()
        );
        for (lang, (p, t)) in &self.by_lang {
            out.push_str(&format!("  {lang:<9} {p}/{t}\n"));
        }
        if !self.failures.is_empty() {
            out.push_str("First failures:\n");
            for (text, why) in &self.failures {
                out.push_str(&format!("  \"{text}\": {why}\n"));
            }
        }
        out
    }
}

/// Runs every phrase through `understand` and scores the answers. An error
/// from `understand` counts as a failure.
pub fn run<E: std::fmt::Display>(
    phrases: &[Phrase],
    mut understand: impl FnMut(&str) -> Result<Intent, E>,
) -> Score {
    let mut score = Score::default();
    for p in phrases {
        let result = understand(&p.text)
            .map_err(|e| e.to_string())
            .and_then(|got| check(p, &got));
        let entry = score.by_lang.entry(p.lang.clone()).or_default();
        entry.1 += 1;
        score.total += 1;
        match result {
            Ok(()) => {
                entry.0 += 1;
                score.passed += 1;
            }
            Err(why) if score.failures.len() < 10 => score.failures.push((p.text.clone(), why)),
            Err(_) => {}
        }
    }
    score
}

#[cfg(test)]
mod tests {
    use super::*;

    fn intent(i: &str, skill: Option<&str>, task: Option<&str>) -> Intent {
        Intent {
            intent: i.into(),
            skill: skill.map(String::from),
            task_type: task.map(String::from),
            ..Intent::default()
        }
    }

    #[test]
    fn repo_set_has_120_valid_phrases_in_four_languages() {
        let phrases = load(&default_path()).unwrap();
        assert_eq!(phrases.len(), 120);
        for lang in ["en", "hi", "hinglish", "haryanvi"] {
            assert!(phrases.iter().any(|p| p.lang == lang), "{lang}");
        }
        for p in &phrases {
            assert!(
                crate::brain::INTENTS.contains(&p.intent.as_str()),
                "{}",
                p.text
            );
        }
    }

    #[test]
    fn checks_intent_skill_and_task_type() {
        let p = Phrase {
            text: "open spotify".into(),
            lang: "en".into(),
            intent: "system_action".into(),
            skill: Some("open_app".into()),
            task_type: None,
        };
        assert!(
            check(
                &p,
                &intent("system_action", Some("open_app"), Some("system"))
            )
            .is_ok()
        );
        assert!(
            check(&p, &intent("system_action", Some("time"), None))
                .unwrap_err()
                .contains("skill")
        );
        assert!(
            check(&p, &intent("delegate", None, None))
                .unwrap_err()
                .contains("intent")
        );
    }

    #[test]
    fn scores_with_a_fake_brain() {
        let phrases = load(&default_path()).unwrap();
        // A fake brain that always says "unknown": only the "unknown" phrases pass.
        let score = run(&phrases, |_| Ok::<_, String>(intent("unknown", None, None)));
        let expected = phrases.iter().filter(|p| p.intent == "unknown").count();
        assert_eq!((score.passed, score.total), (expected, phrases.len()));
        assert_eq!(score.failures.len(), 10);
        let report = score.report("fake");
        assert!(report.starts_with(&format!("Model fake: {expected}/{} passed", phrases.len())));
        assert!(report.contains("hinglish"));
        // Errors count as failures.
        let errors = run(&phrases[..3], |_| Err::<Intent, _>("down"));
        assert_eq!(errors.passed, 0);
        assert_eq!(errors.failures[0].1, "down");
    }
}
