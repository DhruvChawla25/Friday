// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! The language Friday replies in. Friday *understands* English, Hindi and
//! Hinglish whatever this is set to; this only changes how it talks back.
//! English and Haryanvi are switched on; Hinglish and Hindi are defined and
//! come later.

use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ReplyLanguage {
    English,
    Hinglish,
    Hindi,
    Haryanvi,
}

impl ReplyLanguage {
    pub const ALL: [ReplyLanguage; 4] = [
        ReplyLanguage::English,
        ReplyLanguage::Haryanvi,
        ReplyLanguage::Hinglish,
        ReplyLanguage::Hindi,
    ];

    pub fn id(self) -> &'static str {
        match self {
            ReplyLanguage::English => "english",
            ReplyLanguage::Hinglish => "hinglish",
            ReplyLanguage::Hindi => "hindi",
            ReplyLanguage::Haryanvi => "haryanvi",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            ReplyLanguage::English => "English",
            ReplyLanguage::Hinglish => "Hinglish",
            ReplyLanguage::Hindi => "Hindi",
            ReplyLanguage::Haryanvi => "Haryanvi",
        }
    }

    /// Whether it can be chosen yet. For now: English and Haryanvi.
    pub fn available(self) -> bool {
        matches!(self, ReplyLanguage::English | ReplyLanguage::Haryanvi)
    }

    pub fn parse(text: &str) -> Option<ReplyLanguage> {
        let t = text.trim().to_lowercase();
        ReplyLanguage::ALL.into_iter().find(|l| l.id() == t)
    }

    /// Added to Friday's system prompt. Only the `reply` text changes: the
    /// JSON keys, intents, skills, app names, commands and every brief sent
    /// to an agent stay in English.
    pub fn instruction(self) -> &'static str {
        match self {
            ReplyLanguage::English => {
                "Reply language: English. Write the \"reply\" field in plain, calm English, whatever language the user wrote in."
            }
            ReplyLanguage::Haryanvi => {
                "Reply language: Haryanvi. Write the \"reply\" field in Haryanvi, in Roman letters, with its warm, blunt, playful village style \
(e.g. \"Ram Ram bhai!\", \"ke haal se?\", \"manne / thanne\", \"se\" for \"hai\", \"ghana\" for \"very\", \"tau\", \"chal\", \"kar diya / ho gaya\" as \"kar diya re / ho lia\"), \
whatever language the user wrote in. Keep it short and friendly, never rude or insulting. Keep technical words, app names, numbers, times and commands exactly as they are, \
in English (for example \"WhatsApp\", \"Claude Code\", \"34%\", \"fridayd approve 7\"). The facts must be exactly the same as in English: the style changes, never the meaning. \
Example: \"Opening WhatsApp.\" becomes \"Le bhai, WhatsApp khol diya.\" and \"Your Claude limit is 34% used.\" becomes \"Tau, Claude ki limit 34% laag li se.\""
            }
            ReplyLanguage::Hinglish => {
                "Reply language: Hinglish. Write the \"reply\" field in Hinglish (Hindi in Roman letters mixed with English words), keeping technical words in English."
            }
            ReplyLanguage::Hindi => {
                "Reply language: Hindi. Write the \"reply\" field in Hindi (Devanagari), keeping app names, technical words and commands in English."
            }
        }
    }
}

/// `reply-language` next to the task database (one word, e.g. `haryanvi`).
pub fn default_file() -> PathBuf {
    crate::tasks::default_db_path().with_file_name("reply-language")
}

/// The chosen language; English when unset, unknown, or not available yet.
pub fn read(file: &Path) -> ReplyLanguage {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|t| ReplyLanguage::parse(&t))
        .filter(|l| l.available())
        .unwrap_or(ReplyLanguage::English)
}

pub fn set(file: &Path, lang: ReplyLanguage) -> Result<(), String> {
    if !lang.available() {
        return Err(format!(
            "{} replies are coming later. For now choose: {}.",
            lang.name(),
            available_names()
        ));
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(file, format!("{}\n", lang.id())).map_err(|e| e.to_string())
}

fn available_names() -> String {
    ReplyLanguage::ALL
        .into_iter()
        .filter(|l| l.available())
        .map(|l| l.id())
        .collect::<Vec<_>>()
        .join(", ")
}

/// `fridayd language [english|haryanvi]`.
pub fn run_cli(file: &Path, args: &[String]) -> Result<String, String> {
    match args.first() {
        None => {
            let current = read(file);
            let mut out = format!("Friday replies in {}.\n", current.name());
            for l in ReplyLanguage::ALL {
                let mark = if l == current { "*" } else { " " };
                let note = if l.available() { "" } else { " (coming later)" };
                out.push_str(&format!("  {mark} {}{note}\n", l.id()));
            }
            out.push_str("Change it with: fridayd language <name>\n");
            Ok(out)
        }
        Some(name) => {
            let lang = ReplyLanguage::parse(name).ok_or_else(|| {
                format!(
                    "Unknown language \"{name}\". Choose: {}.",
                    available_names()
                )
            })?;
            set(file, lang)?;
            Ok(match lang {
                ReplyLanguage::Haryanvi => {
                    "Ram Ram! Ib te Friday Haryanvi mein baat karega.\n".into()
                }
                other => format!("Friday will reply in {}.\n", other.name()),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(tag: &str) -> PathBuf {
        let f = std::env::temp_dir()
            .join(format!("friday-lang-{tag}-{}", std::process::id()))
            .join("reply-language");
        let _ = std::fs::remove_file(&f);
        f
    }

    #[test]
    fn only_english_and_haryanvi_for_now() {
        let on: Vec<&str> = ReplyLanguage::ALL
            .into_iter()
            .filter(|l| l.available())
            .map(|l| l.id())
            .collect();
        assert_eq!(on, vec!["english", "haryanvi"]);
    }

    #[test]
    fn default_is_english_and_choice_is_remembered() {
        let f = file("set");
        assert_eq!(read(&f), ReplyLanguage::English);
        assert_eq!(
            run_cli(&f, &["Haryanvi".into()]).unwrap(),
            "Ram Ram! Ib te Friday Haryanvi mein baat karega.\n"
        );
        assert_eq!(read(&f), ReplyLanguage::Haryanvi);
        let list = run_cli(&f, &[]).unwrap();
        assert!(list.starts_with("Friday replies in Haryanvi.\n"));
        assert!(list.contains("  * haryanvi\n") && list.contains("hindi (coming later)"));
        run_cli(&f, &["english".into()]).unwrap();
        assert_eq!(read(&f), ReplyLanguage::English);
    }

    #[test]
    fn later_languages_are_refused_politely() {
        let f = file("later");
        let err = run_cli(&f, &["hindi".into()]).unwrap_err();
        assert_eq!(
            err,
            "Hindi replies are coming later. For now choose: english, haryanvi."
        );
        assert!(run_cli(&f, &["hinglish".into()]).is_err());
        assert!(
            run_cli(&f, &["klingon".into()])
                .unwrap_err()
                .starts_with("Unknown language")
        );
        // A file edited by hand to a later language still reads as English.
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, "hindi\n").unwrap();
        assert_eq!(read(&f), ReplyLanguage::English);
    }

    #[test]
    fn instructions_keep_facts_and_commands_in_english() {
        let h = ReplyLanguage::Haryanvi.instruction();
        assert!(h.contains("\"reply\" field"));
        assert!(h.contains("never the meaning"));
        assert!(h.contains("never rude"));
        assert!(h.contains("fridayd approve 7"));
        assert!(
            ReplyLanguage::English
                .instruction()
                .contains("whatever language the user wrote in")
        );
    }
}
