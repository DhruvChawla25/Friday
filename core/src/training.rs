// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Training data export (step 1 of `ai/training/README.md`): turns labelled
//! phrases into MLX chat-format JSONL, split 80/10/10 into train, valid and
//! test. Past requests (opt-in) are written unlabelled, masked, for you to
//! label. Nothing is uploaded anywhere.

use serde_json::{Value, json};
use std::path::Path;

/// A stable split: the same phrase always lands in the same file.
pub fn bucket(text: &str) -> &'static str {
    // FNV-1a, so the split does not change between Rust versions.
    let mut h: u32 = 0x811c_9dc5;
    for b in text.as_bytes() {
        h ^= u32::from(*b);
        h = h.wrapping_mul(0x0100_0193);
    }
    match h % 10 {
        0 => "valid",
        1 => "test",
        _ => "train",
    }
}

/// A short English reply for a labelled phrase, so the model learns the
/// voice too ("Factual and brief").
pub fn reply_for(label: &Value) -> String {
    let app = label["args"]["app"].as_str().unwrap_or("it");
    match (label["intent"].as_str(), label["skill"].as_str()) {
        (Some("system_action"), Some("open_app")) => format!("Opening {app}."),
        (Some("system_action"), Some("quit_app")) => format!("Quit {app}? This closes it."),
        (Some("system_action"), Some("time")) => "Here is the time.".into(),
        (Some("system_action"), Some("date")) => "Here is the date.".into(),
        (Some("system_action"), Some("memory_add")) => "Saved to memory.".into(),
        (Some("system_action"), Some("memory_list")) => "Here is what I remember.".into(),
        (Some("system_action"), Some("memory_wipe")) => {
            "Wipe all memory? This cannot be undone.".into()
        }
        (Some("system_action"), Some("usage")) => "Here is your AI usage.".into(),
        (Some("system_action"), Some("agents_list")) => "Here are the AIs on this Mac.".into(),
        (Some("system_action"), Some("study_mode")) => {
            if label["args"]["on"].as_bool() == Some(false) {
                "Study mode off.".into()
            } else {
                "Study mode on: only approvals and failures will notify you.".into()
            }
        }
        (Some("delegate"), _) if label["task_type"] == "private" => {
            "This stays on your Mac: sending it to the local model.".into()
        }
        (Some("delegate"), _) => "On it. I'll pick the best AI and keep you posted.".into(),
        (Some("answer"), _) => "Here is a short answer.".into(),
        (Some("ask_user"), _) => "What exactly should it do? One line is enough.".into(),
        _ => "I can't do that. Try a command like \"open WhatsApp\".".into(),
    }
}

/// The same reply in Haryanvi (Roman letters, playful, the facts unchanged;
/// app names and commands stay in English). Please review these: they are
/// a starting point for your own Haryanvi phrases.
pub fn haryanvi_reply_for(label: &Value) -> String {
    let app = label["args"]["app"].as_str().unwrap_or("isne");
    match (label["intent"].as_str(), label["skill"].as_str()) {
        (Some("system_action"), Some("open_app")) => format!("Le bhai, {app} khol diya."),
        (Some("system_action"), Some("quit_app")) => format!("{app} band kar du ke? Bata de."),
        (Some("system_action"), Some("time")) => "Ye le time, bhai.".into(),
        (Some("system_action"), Some("date")) => "Ye le taareek, bhai.".into(),
        (Some("system_action"), Some("memory_add")) => "Yaad kar liya, tau.".into(),
        (Some("system_action"), Some("memory_list")) => "Ye rahya jo manne yaad se.".into(),
        (Some("system_action"), Some("memory_wipe")) => {
            "Saari yaadaan mita du ke? Wapas na aavengi.".into()
        }
        (Some("system_action"), Some("usage")) => "Ye le thari AI usage, bhai.".into(),
        (Some("system_action"), Some("agents_list")) => "Ye rahe thare Mac pe AI.".into(),
        (Some("system_action"), Some("study_mode")) => {
            if label["args"]["on"].as_bool() == Some(false) {
                "Study mode band kar diya.".into()
            } else {
                "Study mode on, bhai. Ib bas zaroori baat pe bolunga.".into()
            }
        }
        (Some("delegate"), _) if label["task_type"] == "private" => {
            "Ya baat thare Mac pe hi rahegi, local model ne de di.".into()
        }
        (Some("delegate"), _) => {
            "Theek se bhai, sabte badhiya AI ne kaam de diya. Bata dunga.".into()
        }
        (Some("answer"), _) => "Le, chhota sa jawab.".into(),
        (Some("ask_user"), _) => "Ke karna se, ek line mein bata de.".into(),
        _ => "Yo na ho sake bhai. \"WhatsApp khol\" jisa kuch bol.".into(),
    }
}

/// The assistant message: the full intent JSON in the system prompt's shape.
pub fn target(label: &Value) -> Value {
    json!({
        "intent": label["intent"],
        "task_type": label.get("task_type").cloned().unwrap_or(Value::Null),
        "skill": label.get("skill").cloned().unwrap_or(Value::Null),
        "args": label.get("args").cloned().unwrap_or(json!({})),
        "agent_hint": label.get("agent_hint").cloned().unwrap_or(Value::Null),
        "needs_approval": label.get("needs_approval").and_then(Value::as_bool).unwrap_or(false),
        "missing": [],
        "reply": reply_for(label),
    })
}

/// One MLX chat example in English (the plain system prompt).
pub fn example(system: &str, label: &Value) -> Value {
    json!({ "messages": [
        { "role": "system", "content": system },
        { "role": "user", "content": label["text"] },
        { "role": "assistant", "content": target(label).to_string() },
    ]})
}

/// The same example with the Haryanvi reply-language line (as `fridayd`
/// adds it) and the Haryanvi reply.
pub fn example_haryanvi(system: &str, label: &Value) -> Value {
    let lang = crate::language::ReplyLanguage::Haryanvi;
    let system = format!("{}\n\n{}\n", system.trim_end(), lang.instruction());
    let mut answer = target(label);
    answer["reply"] = Value::String(haryanvi_reply_for(label));
    json!({ "messages": [
        { "role": "system", "content": system },
        { "role": "user", "content": label["text"] },
        { "role": "assistant", "content": answer.to_string() },
    ]})
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub train: usize,
    pub valid: usize,
    pub test: usize,
    pub unlabelled: usize,
}

/// Writes `train.jsonl`, `valid.jsonl`, `test.jsonl` (and `unlabelled.jsonl`
/// when `history` is given) into `out`.
pub fn export(
    phrases_jsonl: &str,
    system: &str,
    history: Option<&[String]>,
    secrets: &[String],
    out: &Path,
) -> Result<Counts, String> {
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut files: [(&str, String); 3] = [
        ("train", String::new()),
        ("valid", String::new()),
        ("test", String::new()),
    ];
    let mut counts = Counts::default();
    for (i, line) in phrases_jsonl
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
    {
        let label: Value =
            serde_json::from_str(line).map_err(|e| format!("line {}: {e}", i + 1))?;
        let text = label["text"]
            .as_str()
            .ok_or(format!("line {}: no text", i + 1))?;
        // Both reply styles of a phrase land in the same split, so a test
        // phrase is never seen in training in the other style.
        let b = bucket(text);
        for ex in [example(system, &label), example_haryanvi(system, &label)] {
            let row = crate::redact::redact(&ex.to_string(), secrets);
            files
                .iter_mut()
                .find(|(n, _)| *n == b)
                .expect("bucket")
                .1
                .push_str(&(row + "\n"));
            match b {
                "train" => counts.train += 1,
                "valid" => counts.valid += 1,
                _ => counts.test += 1,
            }
        }
    }
    for (name, text) in &files {
        std::fs::write(out.join(format!("{name}.jsonl")), text).map_err(|e| e.to_string())?;
    }
    if let Some(requests) = history {
        let text: String = requests
            .iter()
            .map(|r| json!({ "text": crate::redact::redact(r, secrets) }).to_string() + "\n")
            .collect();
        counts.unlabelled = requests.len();
        std::fs::write(out.join("unlabelled.jsonl"), text).map_err(|e| e.to_string())?;
    }
    Ok(counts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_is_stable_and_roughly_80_10_10() {
        assert_eq!(bucket("open spotify"), bucket("open spotify"));
        let phrases = std::fs::read_to_string(crate::eval::default_path()).unwrap();
        let mut n = [0usize; 3];
        for line in phrases.lines() {
            let v: Value = serde_json::from_str(line).unwrap();
            match bucket(v["text"].as_str().unwrap()) {
                "train" => n[0] += 1,
                "valid" => n[1] += 1,
                _ => n[2] += 1,
            }
        }
        assert_eq!(n.iter().sum::<usize>(), phrases.lines().count());
        assert!(n[0] >= 65 && n[1] >= 3 && n[2] >= 3, "{n:?}");
    }

    #[test]
    fn examples_follow_the_system_prompt_schema() {
        let label: Value = serde_json::from_str(
            r#"{"text": "whatsapp kholo", "lang": "hinglish", "intent": "system_action", "skill": "open_app", "args": {"app": "WhatsApp"}}"#,
        ).unwrap();
        let ex = example("SYSTEM", &label);
        assert_eq!(ex["messages"][0]["content"], "SYSTEM");
        assert_eq!(ex["messages"][1]["content"], "whatsapp kholo");
        let answer =
            crate::brain::parse_intent(ex["messages"][2]["content"].as_str().unwrap()).unwrap();
        assert_eq!(answer.skill.as_deref(), Some("open_app"));
        assert_eq!(answer.reply, "Opening WhatsApp.");
        assert!(!answer.needs_approval);
    }

    #[test]
    fn haryanvi_rows_keep_the_facts() {
        let label: Value = serde_json::from_str(
            r#"{"text": "open spotify", "lang": "en", "intent": "system_action", "skill": "open_app", "args": {"app": "Spotify"}}"#,
        ).unwrap();
        let ex = example_haryanvi("SYSTEM", &label);
        let system = ex["messages"][0]["content"].as_str().unwrap();
        assert!(system.starts_with("SYSTEM\n\nReply language: Haryanvi."));
        let answer =
            crate::brain::parse_intent(ex["messages"][2]["content"].as_str().unwrap()).unwrap();
        assert_eq!(answer.reply, "Le bhai, Spotify khol diya.");
        assert_eq!(
            answer.skill.as_deref(),
            Some("open_app"),
            "only the reply changes"
        );
        assert_eq!(answer.args["app"], "Spotify");
        let phrases = std::fs::read_to_string(crate::eval::default_path()).unwrap();
        for line in phrases.lines() {
            let label: Value = serde_json::from_str(line).unwrap();
            let h = haryanvi_reply_for(&label);
            assert!(!h.is_empty() && h != reply_for(&label), "{}", label["text"]);
        }
    }

    #[test]
    fn every_repo_phrase_exports_to_a_valid_intent() {
        let phrases = std::fs::read_to_string(crate::eval::default_path()).unwrap();
        for line in phrases.lines() {
            let label: Value = serde_json::from_str(line).unwrap();
            let t = target(&label).to_string();
            let parsed = crate::brain::parse_intent(&t).unwrap();
            assert_eq!(parsed.intent, label["intent"].as_str().unwrap());
            assert!(!parsed.reply.is_empty());
        }
    }

    #[test]
    fn writes_files_and_masks_secrets() {
        let out = std::env::temp_dir().join(format!("friday-training-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        let phrases = std::fs::read_to_string(crate::eval::default_path()).unwrap();
        let history =
            vec!["deploy with token ghp_0123456789abcdefABCDEF0123456789abcd".to_string()];
        let c = export(&phrases, "SYS", Some(&history), &[], &out).unwrap();
        assert_eq!(
            c.train + c.valid + c.test,
            2 * phrases.lines().count(),
            "English + Haryanvi per phrase"
        );
        assert_eq!(c.unlabelled, 1);
        let train = std::fs::read_to_string(out.join("train.jsonl")).unwrap();
        assert_eq!(train.lines().count(), c.train);
        let unlabelled = std::fs::read_to_string(out.join("unlabelled.jsonl")).unwrap();
        assert!(unlabelled.contains("[secret]") && !unlabelled.contains("ghp_0123"));
        let _ = std::fs::remove_dir_all(&out);
        assert!(export("not json", "S", None, &[], &out).is_err());
        let _ = std::fs::remove_dir_all(&out);
    }
}
