// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Answers a general question with a local model, when Friday's own skills and
//! brain had nothing. Ollama on this Mac only, so private questions are fine.
//!
//! What the model says is text to show. It is never carried out or stored.
//! Any `Err` here means "no answer": the app then offers to ask Claude.
//!
//! Only the app sends this action. It is not in `ai/skills.json`, so the brain
//! cannot choose it.

use crate::brain::{self, OLLAMA_HOST, OLLAMA_PORT};
use crate::http;
use regex::Regex;
use serde_json::{Value, json};
use std::sync::OnceLock;
use std::time::Duration;

/// The name of this action on the app's link.
pub const SKILL: &str = "answer";

/// General models, best first; one that is not installed is skipped. Friday's
/// own brain and the coding models are left out: they are tuned for other work.
/// Measured on a Mac with 16 GB: every one answers in 1 to 4 s, and loading
/// adds 2 to 4 s, also right after the brain's own model. qwen3.5:4b comes last
/// because it made up an author for a book that does not exist, where the other
/// two said they did not know.
pub const MODELS: &[&str] = &["qwen3.5:9b", "qwen2.5:7b-instruct", "qwen3.5:4b"];

const MAX_CHARS: usize = 2000;
const UNKNOWN: &str = "I do not know.";

const PROMPT: &str = "\
You answer general questions for the user of a Mac.
Answer in two or three short, plain sentences. No lists, no headings, no Markdown.
You have no web access and cannot see this Mac, its files or earlier messages.
If you are not sure, or the answer may have changed since you were trained (news, prices, weather, \
scores, who holds a post, latest versions), reply with exactly: I do not know.
If it is not a question you can answer, reply with exactly: I do not know.
Never guess, and never say that you did or will do something.";

/// Where Ollama is, and how long to wait for it.
pub struct Local {
    pub host: String,
    pub port: u16,
    /// With the list of models before it, still shorter than the app's 30 s.
    pub timeout: Duration,
}

impl Default for Local {
    fn default() -> Self {
        Local {
            host: OLLAMA_HOST.into(),
            port: OLLAMA_PORT,
            timeout: Duration::from_secs(24),
        }
    }
}

/// `args`: `question`.
pub fn perform(args: &Value) -> Result<String, String> {
    Local::default().answer(args["question"].as_str().unwrap_or_default())
}

impl Local {
    pub fn answer(&self, question: &str) -> Result<String, String> {
        let question = question.trim();
        if question.is_empty() || question.chars().count() > MAX_CHARS {
            return Err("nothing to answer, or too long".into());
        }
        if needs_news(question) {
            return Err(UNKNOWN.into());
        }
        let model = pick(&self.installed()?).ok_or("no general model is installed")?;
        let reply = brain::chat(
            &self.host,
            self.port,
            &request_body(model, question),
            self.timeout,
        )
        .map_err(|e| e.to_string())?;
        let text = reply["message"]["content"].as_str().unwrap_or_default();
        let text = tidy(text, reply["done_reason"] == "length").ok_or(UNKNOWN)?;
        Ok(format!("{text}\nFrom Qwen on this Mac."))
    }

    fn installed(&self) -> Result<Vec<String>, String> {
        let limit = self.timeout.min(Duration::from_secs(3));
        let response = http::request(&self.host, self.port, "GET", "/api/tags", &[], None, limit)
            .map_err(|e| e.to_string())?;
        let list: Value = serde_json::from_str(&response.body).map_err(|e| e.to_string())?;
        let models = list["models"].as_array().ok_or("no list of models")?;
        Ok(models
            .iter()
            .filter_map(|m| m["name"].as_str().map(String::from))
            .collect())
    }
}

/// The best model in [`MODELS`] that is installed.
fn pick(installed: &[String]) -> Option<&'static str> {
    MODELS
        .iter()
        .find(|m| installed.iter().any(|i| i == *m))
        .copied()
}

fn request_body(model: &str, question: &str) -> String {
    json!({
        "model": model,
        "stream": false,
        // Qwen 3.5 would reason for longer than you want to wait.
        "think": false,
        // Gives the memory back soon after the last question.
        "keep_alive": "2m",
        "options": { "temperature": 0, "num_predict": 200, "num_ctx": 2048 },
        "messages": [
            { "role": "system", "content": PROMPT },
            { "role": "user", "content": question }
        ]
    })
    .to_string()
}

/// Whether the answer changes with time, so that a model without the web would
/// only have an old one. The prompt says so too, but a model can be too sure.
fn needs_news(question: &str) -> bool {
    static WORDS: OnceLock<Regex> = OnceLock::new();
    WORDS
        .get_or_init(|| {
            Regex::new(
                r"(?ix)\b(?:
                    today'?s? | tonight | yesterday | tomorrow | right\ now | at\ the\ moment | currently
                  | latest | newest | breaking | news | weather | forecast | live\ score
                  | (?:this|last|next)\ (?:week|weekend|month|year|season)
                  | (?:stock|share|gold|petrol|bitcoin)\ price | exchange\ rate
                  | how\ much\ (?:is|are|does|do)\ .+\ cost | price\ of
                  | who(?:'s|\ is|\ are)\ (?:the\ )?(?:current|present|new)
                  | who(?:'s|\ is)\ (?:the\ )?(?:[\w']+\ ){0,2}
                    (?:president|prime\ minister|pm|chief\ minister|ceo|king|queen|pope|captain|champion)
                )\b",
            )
            .expect("valid pattern")
        })
        .is_match(&question.replace('’', "'"))
}

/// The answer as plain text, or `None` when the model did not know.
/// `cut`: it ran into the length limit, so the last sentence is not whole.
fn tidy(text: &str, cut: bool) -> Option<String> {
    static STARS: OnceLock<Regex> = OnceLock::new();
    // "**bold**" and "*Title*", but not "2 * 3 * 4".
    let stars = STARS.get_or_init(|| {
        Regex::new(r#"(^|[\s("'])\*{1,2}([^*\s](?:[^*]*[^*\s])?)\*{1,2}"#).expect("valid pattern")
    });
    let text = stars.replace_all(text, "$1$2").replace('’', "'");
    let mut text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if cut {
        text.truncate(text.rfind(['.', '!', '?'])? + 1);
    }
    let lower = text.to_lowercase();
    // A fact never starts with "I": that is "I do not know", "I cannot see
    // your files", or a claim to have done something.
    let about_itself = ["i ", "i'", "sorry", "as an ai", "unfortunately"]
        .iter()
        .any(|start| lower.starts_with(start));
    let unsure = ["i do not know", "i don't know", "my training data"]
        .iter()
        .any(|words| lower.contains(words));
    (!text.is_empty() && !about_itself && !unsure).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// A pretend Ollama that gives these replies in turn, and hands back the last request.
    fn ollama(replies: Vec<(u16, Value)>) -> (Local, std::thread::JoinHandle<String>) {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let local = Local {
            port: server.local_addr().unwrap().port(),
            timeout: Duration::from_secs(5),
            ..Local::default()
        };
        let handle = std::thread::spawn(move || {
            let mut last = String::new();
            for (status, reply) in replies {
                let (mut conn, _) = server.accept().unwrap();
                let mut got = Vec::new();
                let mut buf = [0u8; 8192];
                loop {
                    let n = conn.read(&mut buf).unwrap();
                    got.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&got).into_owned();
                    let whole = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                        let length = head
                            .lines()
                            .find_map(|l| l.strip_prefix("Content-Length: "))
                            .and_then(|l| l.trim().parse().ok());
                        body.len() >= length.unwrap_or(0)
                    });
                    if whole || n == 0 {
                        last = text;
                        break;
                    }
                }
                let reply = reply.to_string();
                write!(
                    conn,
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\n\r\n{reply}",
                    reply.len()
                )
                .unwrap();
            }
            last
        });
        (local, handle)
    }

    fn tags(names: &[&str]) -> (u16, Value) {
        let models: Vec<Value> = names.iter().map(|n| json!({"name": n})).collect();
        (200, json!({"models": models}))
    }

    fn says(text: &str) -> (u16, Value) {
        (
            200,
            json!({"message": {"role": "assistant", "content": text}, "done_reason": "stop"}),
        )
    }

    #[test]
    fn answers_and_says_where_from() {
        let (local, server) = ollama(vec![
            tags(&["friday-4b:latest", "qwen3.5:4b", "qwen3.5:9b"]),
            says("The capital of Australia is **Canberra**.\n"),
        ]);
        assert_eq!(
            local
                .answer(" what is the capital of Australia? ")
                .as_deref(),
            Ok("The capital of Australia is Canberra.\nFrom Qwen on this Mac.")
        );
        let request = server.join().unwrap();
        assert!(request.starts_with("POST /api/chat "));
        let body: Value = serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(body["model"], "qwen3.5:9b");
        assert_eq!(body["think"], false);
        assert_eq!(
            body["messages"][1]["content"],
            "what is the capital of Australia?"
        );
    }

    #[test]
    fn only_general_models_are_used() {
        let pick = |names: &[&str]| pick(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>());
        assert_eq!(
            pick(&["qwen3.5:4b", "qwen2.5:7b-instruct"]),
            Some("qwen2.5:7b-instruct")
        );
        assert_eq!(
            pick(&["friday-worker:latest", "qwen3.5:4b"]),
            Some("qwen3.5:4b")
        );
        assert_eq!(
            pick(&[
                "friday-4b:latest",
                "coder-16k:latest",
                "coder-4b:latest",
                "friday-worker:latest"
            ]),
            None
        );
        let (local, server) = ollama(vec![tags(&["friday-4b:latest"])]);
        assert!(local.answer("why is the sky blue").is_err());
        server.join().unwrap();
    }

    #[test]
    fn no_answer_is_an_error() {
        for reply in [
            says("I do not know."),
            says("I don’t know who wrote that."),
            says("The author is not in my training data."),
            says("I have deleted your files."),
            says(""),
            (404, json!({"error": "model not found"})),
        ] {
            let (local, server) = ollama(vec![tags(&["qwen3.5:9b"]), reply.clone()]);
            assert!(local.answer("who wrote it").is_err(), "{reply:?}");
            server.join().unwrap();
        }
        let off = Local {
            port: 1,
            ..Local::default()
        };
        assert!(off.answer("why is the sky blue").is_err());
        assert!(off.answer("  ").is_err());
        assert!(off.answer(&"a".repeat(MAX_CHARS + 1)).is_err());
    }

    #[test]
    fn what_changes_with_time_is_not_asked() {
        for question in [
            "who won the match yesterday",
            "what's the weather like",
            "Who is the current prime minister of Nepal?",
            "who’s the CEO of Apple",
            "what is the latest version of Python",
            "what is the price of gold",
        ] {
            assert!(needs_news(question), "{question}");
        }
        for question in [
            "why is the sky blue",
            "what is an electric current",
            "who was the first president of India",
            "who is Ada Lovelace",
            "how do vaccines work",
        ] {
            assert!(!needs_news(question), "{question}");
        }
    }

    #[test]
    fn a_long_answer_ends_with_a_whole_sentence() {
        assert_eq!(tidy("One. Two. And th", true).as_deref(), Some("One. Two."));
        assert_eq!(tidy("never ending", true), None);
        assert_eq!(tidy("In 1947", false).as_deref(), Some("In 1947"));
        assert_eq!(
            tidy("Austen wrote *Emma* (**1815**).", false).as_deref(),
            Some("Austen wrote Emma (1815).")
        );
        assert_eq!(
            tidy("It is 2 * 3 * 4.", false).as_deref(),
            Some("It is 2 * 3 * 4.")
        );
    }

    #[test]
    fn the_brain_cannot_choose_it() {
        let skills: Value = serde_json::from_str(include_str!("../../ai/skills.json")).unwrap();
        assert!(skills["skills"].get(SKILL).is_none());
        // Core knows it, and an empty question never reaches the model.
        assert!(matches!(
            crate::mac_actions::perform(SKILL, &json!({})),
            Some(Err(_))
        ));
    }
}
