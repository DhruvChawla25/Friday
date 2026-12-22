// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! The Friday brain: asks the local model (Ollama on 127.0.0.1:11434) what a
//! message means, using `ai/prompts/system.md`, and parses the JSON intent.
//! Nothing leaves the machine.

use crate::http;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const OLLAMA_HOST: &str = "127.0.0.1";
pub const OLLAMA_PORT: u16 = 11434;

/// What the model decided about one message (see `ai/prompts/system.md`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Intent {
    pub intent: String,
    pub task_type: Option<String>,
    pub skill: Option<String>,
    pub args: serde_json::Map<String, serde_json::Value>,
    pub agent_hint: Option<String>,
    pub needs_approval: bool,
    pub missing: Vec<String>,
    pub reply: String,
}

pub const INTENTS: &[&str] = &[
    "system_action",
    "delegate",
    "answer",
    "ask_user",
    "refuse",
    "unknown",
];

#[derive(Debug)]
pub enum Error {
    /// Ollama is not running or not reachable.
    Unreachable(String),
    /// Ollama answered with an error (e.g. the model is not pulled).
    Ollama(u16, String),
    /// The model's answer was not valid intent JSON.
    BadAnswer(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Unreachable(e) => write!(
                f,
                "Ollama is not reachable on 127.0.0.1:11434 ({e}). Is it running?"
            ),
            Error::Ollama(code, body) => write!(f, "Ollama returned {code}: {body}"),
            Error::BadAnswer(e) => write!(f, "the model's answer was not valid intent JSON: {e}"),
        }
    }
}

impl std::error::Error for Error {}

/// Friday's own fine-tuned model; the name before any `:tag`.
pub const FINE_TUNED: &str = "friday-4b";

fn is_fine_tuned(model: &str) -> bool {
    model.split(':').next() == Some(FINE_TUNED)
}

/// The prompt for `model`, from `$FRIDAY_AI_DIR` or the source tree. The
/// fine-tuned model learnt the skills in training, so it gets a short prompt;
/// every other model needs the full `system.md`.
pub fn prompt_path(model: &str) -> PathBuf {
    let file = if is_fine_tuned(model) {
        "prompts/friday-4b.md"
    } else {
        "prompts/system.md"
    };
    std::env::var_os("FRIDAY_AI_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../ai"))
        .join(file)
}

pub struct Brain {
    pub host: String,
    pub port: u16,
    pub model: String,
    pub system_prompt: String,
    pub timeout: Duration,
}

impl Brain {
    pub fn new(model: &str, system_prompt: String) -> Self {
        Brain {
            host: OLLAMA_HOST.into(),
            port: OLLAMA_PORT,
            model: model.into(),
            system_prompt,
            timeout: Duration::from_secs(60),
        }
    }

    /// Adds the reply-language rule to the system prompt.
    pub fn with_reply_language(mut self, lang: crate::language::ReplyLanguage) -> Self {
        self.system_prompt = format!(
            "{}\n\n{}\n",
            self.system_prompt.trim_end(),
            lang.instruction()
        );
        self
    }

    /// The `/api/chat` request body: JSON mode, temperature 0, no streaming,
    /// and no "thinking" (Qwen 3.5 would reason for seconds before the JSON).
    /// The fine-tuned model writes JSON by itself and runs on Ollama's MLX
    /// engine, which can answer 501 to JSON mode, so it is left out there.
    pub fn request_body(&self, message: &str) -> String {
        let mut body = serde_json::json!({
            "model": self.model,
            "stream": false,
            "think": false,
            // The limits stop a reply that gets stuck repeating a word.
            "options": { "temperature": 0, "repeat_penalty": 1.1, "num_predict": 600 },
            "messages": [
                { "role": "system", "content": self.system_prompt },
                { "role": "user", "content": message }
            ]
        });
        if !is_fine_tuned(&self.model) {
            body["format"] = "json".into();
        }
        body.to_string()
    }

    /// Asks the model what `message` means.
    pub fn understand(&self, message: &str) -> Result<Intent, Error> {
        let chat = chat(
            &self.host,
            self.port,
            &self.request_body(message),
            self.timeout,
        )?;
        let content = chat["message"]["content"]
            .as_str()
            .ok_or_else(|| Error::BadAnswer("no message.content".into()))?;
        read_answer(content, message)
    }
}

/// Sends one `/api/chat` request and returns Ollama's whole reply.
pub fn chat(
    host: &str,
    port: u16,
    body: &str,
    timeout: Duration,
) -> Result<serde_json::Value, Error> {
    let response = http::post_json(host, port, "/api/chat", body, timeout)
        .map_err(|e| Error::Unreachable(e.to_string()))?;
    if response.status != 200 {
        return Err(Error::Ollama(
            response.status,
            response.body.trim().to_string(),
        ));
    }
    serde_json::from_str(&response.body).map_err(|e| Error::BadAnswer(format!("Ollama reply: {e}")))
}

/// The model's answer to `message`, after Core's own rules.
pub fn read_answer(content: &str, message: &str) -> Result<Intent, Error> {
    parse_intent(content).map(|intent| keep_private(tidy(intent, message), message))
}

/// Private words never become a web search, and private work is always marked
/// so, whatever the model said. Goes last, so no other rule can undo it.
fn keep_private(mut intent: Intent, message: &str) -> Intent {
    let text = |name: &str| intent.args.get(name).and_then(|v| v.as_str());
    let searches = intent.skill.as_deref() == Some("web_search")
        // An address with a query in it is a search too.
        || (intent.skill.as_deref() == Some("open_website")
            && text("site").is_some_and(|site| site.contains('?')));
    if !searches && intent.intent != "delegate" {
        return intent;
    }
    let private = intent.task_type.as_deref() == Some("private")
        || crate::privacy::is_private(message)
        || intent
            .args
            .values()
            .filter_map(|v| v.as_str())
            .any(crate::privacy::is_private);
    if !private {
        return intent;
    }
    if searches {
        intent.intent = "delegate".into();
        intent.skill = None;
        intent.args.clear();
        intent.needs_approval = false;
    }
    intent.task_type = Some("private".into());
    intent.agent_hint = None;
    intent.reply = "That is private, so only an AI on your own devices will see it.".into();
    intent
}

/// Whether these words name the server itself, not an app on it.
fn is_the_server(name: &str) -> bool {
    let mut words = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !["my", "the"].contains(w))
        .peekable();
    words.peek().is_some()
        && words.all(|w| ["friday", "home", "arch", "linux", "server", "laptop"].contains(&w))
}

/// "is my blog running on the server" → "blog".
fn app_on_server(message: &str) -> Option<String> {
    static ASKED: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let asked = ASKED.get_or_init(|| {
        regex::Regex::new(r"\bis (?:my |the )?([\w -]+?) (?:still )?(?:up|down|running|working|live)(?: and running)? on (?:my |the )[\w ]*?(?:server|laptop)\b")
            .expect("valid pattern")
    });
    let app = asked.captures(message)?[1].trim().to_string();
    let vague = ["it", "that", "this", "everything", "anything", "what"].contains(&app.as_str());
    (!vague && !is_the_server(&app)).then_some(app)
}

/// Puts right slips the fine-tuned model makes, from the user's own words:
/// "mute" heard as volume down, "stop the music" as quitting Music, the server
/// taken for an app on it, and comparing or researching as one web search.
fn tidy(mut intent: Intent, message: &str) -> Intent {
    let message = message.to_lowercase();
    let said = |word: &str| {
        message
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w == word)
    };
    match intent.skill.as_deref() {
        Some("set_volume") if intent.args.get("level").is_some_and(|l| l == "down") => {
            for word in ["unmute", "mute"] {
                if said(word) {
                    intent.args.insert("level".into(), word.into());
                    break;
                }
            }
        }
        Some("quit_app")
            if said("stop")
                && !said("app")
                && intent
                    .args
                    .get("app")
                    .and_then(|app| app.as_str())
                    .is_some_and(|app| app.eq_ignore_ascii_case("music")) =>
        {
            intent.skill = Some("media_pause".into());
            intent.args.clear();
            intent.reply = "Pausing.".into();
        }
        Some("my_app")
            if intent.args.get("action").is_none_or(|a| a == "status")
                && intent
                    .args
                    .get("app")
                    .and_then(|app| app.as_str())
                    .is_some_and(|app| is_the_server(&app.to_lowercase()))
                && !["start", "stop", "restart", "open"].into_iter().any(said) =>
        {
            intent.skill = Some("server_status".into());
            intent.args.clear();
            intent.reply = "Checking the server.".into();
        }
        Some("server_status") => {
            if let Some(app) = app_on_server(&message) {
                intent.skill = Some("my_app".into());
                intent.args.clear();
                intent.args.insert("app".into(), app.into());
                intent.args.insert("action".into(), "status".into());
                intent.reply = "Checking it.".into();
            }
        }
        // Who is using it up, not how much is left or what is open.
        Some("system_status" | "running_apps")
            if ["eating", "hogging", "using", "draining", "slowing"]
                .into_iter()
                .any(said)
                && ["what", "which", "who", "something"].into_iter().any(said)
                && [
                    "ram",
                    "memory",
                    "cpu",
                    "processor",
                    "battery",
                    "mac",
                    "laptop",
                ]
                .into_iter()
                .any(said)
                && !said("percent")
                && !said("percentage") =>
        {
            intent.skill = Some("app_usage".into());
            intent.args.clear();
            intent.reply = "Checking what is using your Mac.".into();
        }
        // One fact is a search; comparing and researching is work for an agent.
        Some("web_search")
            if ["research", "compare", "comparison"].into_iter().any(said)
                && !["search", "google"].into_iter().any(said) =>
        {
            intent.intent = "delegate".into();
            intent.task_type = Some("research".into());
            intent.skill = None;
            intent.args.clear();
            intent.reply = "I will have that researched.".into();
        }
        _ => {}
    }
    intent
}

/// Whether `ai/skills.json` lists this skill. Built in, so it always matches Core.
fn is_skill(name: &str) -> bool {
    static SKILLS: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    SKILLS.get_or_init(|| {
        serde_json::from_str(include_str!("../../ai/skills.json")).expect("ai/skills.json")
    })["skills"]
        .get(name)
        .is_some()
}

/// Parses the model's text into an [`Intent`]. Tolerates code fences and text
/// around the JSON object; rejects unknown intents.
pub fn parse_intent(text: &str) -> Result<Intent, Error> {
    let start = text
        .find('{')
        .ok_or_else(|| Error::BadAnswer("no JSON object".into()))?;
    let end = text
        .rfind('}')
        .ok_or_else(|| Error::BadAnswer("no JSON object".into()))?;
    if end < start {
        return Err(Error::BadAnswer("no JSON object".into()));
    }
    let mut intent: Intent =
        serde_json::from_str(&text[start..=end]).map_err(|e| Error::BadAnswer(e.to_string()))?;
    if !INTENTS.contains(&intent.intent.as_str()) {
        return Err(Error::BadAnswer(format!(
            "unknown intent \"{}\"",
            intent.intent
        )));
    }
    // The model writes "null" as a string sometimes.
    for field in [
        &mut intent.skill,
        &mut intent.task_type,
        &mut intent.agent_hint,
    ] {
        if field
            .as_deref()
            .is_some_and(|s| s.is_empty() || s == "null")
        {
            *field = None;
        }
    }
    // A made-up skill ("delete_all") must not look like something Friday will do.
    if intent.skill.as_deref().is_some_and(|s| !is_skill(s)) {
        return Ok(Intent {
            intent: "unknown".into(),
            reply: "I cannot do that.".into(),
            ..Intent::default()
        });
    }
    // Never let a secret through: values must be vault references.
    if crate::redact::looks_secret(&serde_json::to_string(&intent.args).unwrap_or_default())
        || crate::redact::looks_secret(&intent.reply)
    {
        return Err(Error::BadAnswer(
            "the answer contained something that looks like a key".into(),
        ));
    }
    Ok(intent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// A one-shot mock Ollama that answers with `reply` and hands back the request.
    fn mock(status: &'static str, reply: String) -> (u16, std::thread::JoinHandle<String>) {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut conn, _) = server.accept().unwrap();
            let mut got = Vec::new();
            let mut buf = [0u8; 8192];
            // Read until the whole body (per Content-Length) has arrived.
            loop {
                let n = conn.read(&mut buf).unwrap();
                got.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&got);
                if let Some(i) = text.find("\r\n\r\n") {
                    let len: usize = text
                        .lines()
                        .find_map(|l| l.strip_prefix("Content-Length: "))
                        .and_then(|v| v.trim().parse().ok())
                        .unwrap_or(0);
                    if got.len() >= i + 4 + len {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{reply}",
                reply.len()
            );
            conn.write_all(response.as_bytes()).unwrap();
            String::from_utf8_lossy(&got).into_owned()
        });
        (port, handle)
    }

    fn brain(port: u16) -> Brain {
        Brain {
            port,
            timeout: Duration::from_secs(5),
            ..Brain::new("qwen2.5:7b-instruct", "You are Friday.".into())
        }
    }

    #[test]
    fn known_slips_are_put_right() {
        let answer = |skill: &str, args: &str, message: &str| {
            let text = format!(
                r#"{{"intent":"system_action","skill":"{skill}","args":{args},"reply":""}}"#
            );
            let intent = tidy(parse_intent(&text).unwrap(), message);
            (intent.skill.unwrap(), intent.args)
        };
        let down = r#"{"level":"down"}"#;
        for (message, level) in [
            ("Hey, mute the sound entirely.", "mute"),
            ("unmute it", "unmute"),
            ("turn it down", "down"),
        ] {
            assert_eq!(answer("set_volume", down, message).1["level"], level);
        }
        let music = r#"{"app":"music"}"#;
        let skill = |message: &str| answer("quit_app", music, message).0;
        assert_eq!(
            skill("That's enough, stop the music please."),
            "media_pause"
        );
        assert_eq!(skill("quit music"), "quit_app");
        assert_eq!(skill("stop the music app"), "quit_app");
        // Missing arguments must not crash it.
        assert_eq!(answer("set_volume", "{}", "mute").0, "set_volume");
    }

    #[test]
    fn close_skills_are_told_apart() {
        let pick = |skill: &str, args: serde_json::Value, message: &str| {
            let answer = serde_json::json!({"intent": "system_action", "skill": skill, "args": args, "reply": ""});
            let got = understood(answer, message);
            (got.skill.unwrap_or(got.intent), got.args)
        };
        let none = || serde_json::json!({});
        let app = |name: &str| serde_json::json!({"app": name, "action": "status"});
        for (skill, args, message, expected) in [
            (
                "my_app",
                app("Arch server"),
                "is the arch server online",
                "server_status",
            ),
            ("my_app", app("tracker"), "is the tracker up", "my_app"),
            (
                "my_app",
                serde_json::json!({"app": "server", "action": "restart"}),
                "restart the server",
                "my_app",
            ),
            (
                "server_status",
                none(),
                "is the coffee site up on my server",
                "my_app",
            ),
            ("server_status", none(), "is the server up", "server_status"),
            (
                "server_status",
                none(),
                "is everything running on the server",
                "server_status",
            ),
            (
                "running_apps",
                none(),
                "which app is using the most memory",
                "app_usage",
            ),
            (
                "system_status",
                none(),
                "what is draining my battery",
                "app_usage",
            ),
            (
                "system_status",
                none(),
                "how much memory am I using",
                "system_status",
            ),
            (
                "running_apps",
                none(),
                "which apps are open",
                "running_apps",
            ),
            (
                "web_search",
                none(),
                "research budget headphones",
                "delegate",
            ),
            (
                "web_search",
                none(),
                "compare the iPad and the Galaxy Tab",
                "delegate",
            ),
            (
                "web_search",
                none(),
                "search the web for research jobs",
                "web_search",
            ),
            ("web_search", none(), "weather in Delhi", "web_search"),
        ] {
            assert_eq!(pick(skill, args, message).0, expected, "{message}");
        }
        let args = pick(
            "server_status",
            none(),
            "Is my habit tracker still running on the arch laptop?",
        )
        .1;
        assert_eq!(args["app"], "habit tracker");
        assert_eq!(args["action"], "status");
        // Research about private matters is still private.
        let answer =
            serde_json::json!({"intent": "system_action", "skill": "web_search", "args": {}});
        let got = understood(answer, "research my symptoms");
        assert_eq!(got.task_type.as_deref(), Some("private"));
    }

    fn understood(answer: serde_json::Value, message: &str) -> Intent {
        read_answer(&answer.to_string(), message).unwrap()
    }

    #[test]
    fn private_words_never_become_a_web_search() {
        let search = |task: &str, query: &str| serde_json::json!({"intent": "system_action", "skill": "web_search", "task_type": task, "args": {"query": query}, "agent_hint": "gemini-cli", "reply": "Searching."});
        for (answer, message) in [
            (
                search("research", "medical report analysis"),
                "read my medical reports and explain them",
            ),
            // Only the query, only the message, or only the model's label gives it away.
            (search("research", "my blood sugar 180"), "is that bad"),
            (
                search("research", "subscriptions"),
                "check my bank statement",
            ),
            (search("private", "goa trip"), "sort the pictures from Goa"),
            (
                serde_json::json!({"intent": "system_action", "skill": "open_website", "args": {"site": "google.com/search?q=rash"}}),
                "google my rash",
            ),
        ] {
            let got = understood(answer, message);
            assert_eq!(got.intent, "delegate", "{message}");
            assert_eq!(got.skill, None, "{message}");
            assert_eq!(got.task_type.as_deref(), Some("private"), "{message}");
            assert_eq!(got.agent_hint, None, "{message}");
            assert!(got.args.is_empty(), "{message}");
        }
        let fine = understood(
            search("research", "best bank to work for in India"),
            "best bank in India to work for",
        );
        assert_eq!(fine.skill.as_deref(), Some("web_search"));
    }

    #[test]
    fn private_work_is_never_for_an_online_agent() {
        let work = |task: &str| serde_json::json!({"intent": "delegate", "task_type": task, "agent_hint": "claude-code", "reply": "On it."});
        let got = understood(work("research"), "summarise my blood test report");
        assert_eq!(got.task_type.as_deref(), Some("private"));
        assert_eq!(got.agent_hint, None);
        let got = understood(work("coding"), "fix the login button");
        assert_eq!(got.task_type.as_deref(), Some("coding"));
        assert_eq!(got.agent_hint.as_deref(), Some("claude-code"));
        // Other skills are carried out on this Mac and stay as they are.
        let mail =
            serde_json::json!({"intent": "system_action", "skill": "mail_unread", "args": {}});
        assert_eq!(
            understood(mail, "any new email for me").skill.as_deref(),
            Some("mail_unread")
        );
    }

    #[test]
    fn a_made_up_skill_is_refused() {
        let text = |skill: &str| {
            format!(
                r#"{{"intent":"system_action","skill":"{skill}","needs_approval":true,"reply":"I am ready to delete all your files. Shall I?"}}"#
            )
        };
        let made_up = parse_intent(&text("delete_all")).unwrap();
        assert_eq!(made_up.intent, "unknown");
        assert_eq!(made_up.skill, None);
        assert_eq!(made_up.reply, "I cannot do that.");
        let real = parse_intent(&text("quit_app")).unwrap();
        assert_eq!(real.skill.as_deref(), Some("quit_app"));
    }

    #[test]
    fn mock_server_round_trip() {
        let content = r#"{"intent":"system_action","task_type":"system","skill":"open_app","args":{"app":"WhatsApp"},"agent_hint":null,"needs_approval":false,"missing":[],"reply":"Opening WhatsApp."}"#;
        let reply = serde_json::json!({"model":"qwen2.5:7b-instruct","message":{"role":"assistant","content":content},"done":true}).to_string();
        let (port, server) = mock("200 OK", reply);
        let intent = brain(port)
            .understand("can you pull up whatsapp for me")
            .unwrap();
        assert_eq!(intent.intent, "system_action");
        assert_eq!(intent.skill.as_deref(), Some("open_app"));
        assert_eq!(intent.args["app"], "WhatsApp");
        assert_eq!(intent.reply, "Opening WhatsApp.");
        let request = server.join().unwrap();
        assert!(request.starts_with("POST /api/chat HTTP/1.1\r\n"));
        let body: serde_json::Value =
            serde_json::from_str(request.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert_eq!(body["format"], "json");
        assert_eq!(body["stream"], false);
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(
            body["messages"][1]["content"],
            "can you pull up whatsapp for me"
        );
    }

    #[test]
    fn ollama_errors_are_reported() {
        let (port, server) = mock("404 Not Found", r#"{"error":"model not found"}"#.into());
        let err = brain(port).understand("hi").unwrap_err();
        assert!(matches!(err, Error::Ollama(404, ref b) if b.contains("model not found")));
        server.join().unwrap();
        let unreachable = brain(1).understand("hi").unwrap_err();
        assert!(unreachable.to_string().contains("Is it running?"));
    }

    #[test]
    fn parsing_is_tolerant_but_strict_on_meaning() {
        let fenced = "```json\n{\"intent\":\"delegate\",\"task_type\":\"website\",\"skill\":\"null\",\"reply\":\"OK\"}\n```";
        let i = parse_intent(fenced).unwrap();
        assert_eq!(i.task_type.as_deref(), Some("website"));
        assert_eq!(i.skill, None);
        assert!(i.missing.is_empty());
        assert!(parse_intent("no json here").is_err());
        assert!(parse_intent(r#"{"intent":"launch_rockets"}"#).is_err());
        let leaky =
            r#"{"intent":"delegate","args":{"token":"ghp_0123456789abcdefABCDEF0123456789abcd"}}"#;
        assert!(parse_intent(leaky).is_err());
        let vault = r#"{"intent":"delegate","args":{"token":"vault:vercel"}}"#;
        assert!(parse_intent(vault).is_ok());
    }

    #[test]
    fn reply_language_goes_into_the_system_prompt() {
        use crate::language::ReplyLanguage;
        let b =
            Brain::new("m", "You are Friday.".into()).with_reply_language(ReplyLanguage::Haryanvi);
        assert!(
            b.system_prompt
                .starts_with("You are Friday.\n\nReply language: Haryanvi.")
        );
        let body: serde_json::Value = serde_json::from_str(&b.request_body("hi")).unwrap();
        assert!(
            body["messages"][0]["content"]
                .as_str()
                .unwrap()
                .contains("Ram Ram bhai")
        );
    }

    #[test]
    fn system_prompt_is_in_the_repo() {
        let text = std::fs::read_to_string(prompt_path("qwen3.5:4b")).unwrap();
        assert!(text.contains("output JSON only"));
        for intent in INTENTS {
            assert!(text.contains(intent), "{intent}");
        }
    }

    #[test]
    fn fine_tuned_model_gets_the_short_prompt() {
        for name in ["friday-4b", "friday-4b:latest"] {
            assert!(
                prompt_path(name).ends_with("prompts/friday-4b.md"),
                "{name}"
            );
        }
        let format = |m: &str| {
            let body = Brain::new(m, String::new()).request_body("hi");
            serde_json::from_str::<serde_json::Value>(&body).unwrap()["format"].clone()
        };
        assert!(format("friday-4b").is_null());
        assert_eq!(format("qwen3.5:4b"), "json");
        assert!(prompt_path("friday-4b-old").ends_with("prompts/system.md"));
        let text = std::fs::read_to_string(prompt_path(FINE_TUNED)).unwrap();
        for key in ["JSON", "intent", "skill", "args", "reply"] {
            assert!(text.contains(key), "{key}");
        }
    }
}
