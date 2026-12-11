// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Turns what an agent printed into a result Friday can use: the final text,
//! cost and usage when the tool reports them, errors, and whether the agent
//! stopped because it hit its usage limit (so the router can fall back).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct RunResult {
    /// The agent's final answer (may be empty).
    pub text: String,
    pub is_error: bool,
    /// The agent stopped because its plan or quota limit was reached.
    pub limit_reached: bool,
    pub cost_usd: Option<f64>,
    pub usage: Option<Usage>,
    /// Error messages seen in the output.
    pub errors: Vec<String>,
    /// The agent's session id, to resume later.
    pub session_id: Option<String>,
}

/// Phrases tools print when a usage limit or quota is hit (lower case).
const LIMIT_PHRASES: &[&str] = &[
    "usage limit reached",
    "limit reached",
    "rate limit exceeded",
    "quota exceeded",
    "exceeded your current quota",
    "insufficient_quota",
    "resource_exhausted",
    "too many requests",
];

/// Whether `text` says a usage limit or quota was hit.
pub fn mentions_limit(text: &str) -> bool {
    let lower = text.to_lowercase();
    LIMIT_PHRASES.iter().any(|p| lower.contains(p))
}

// ---------------------------------------------------------------------------
// Claude Code: `claude -p ... --output-format stream-json --verbose`
// One JSON object per line: `system` (init), `assistant`/`user` messages, and
// one final `result` line with the answer, cost and usage.

#[derive(Deserialize)]
struct Line {
    #[serde(rename = "type")]
    kind: String,
    subtype: Option<String>,
    is_error: Option<bool>,
    result: Option<String>,
    total_cost_usd: Option<f64>,
    usage: Option<RawUsage>,
    session_id: Option<String>,
    message: Option<Message>,
    error: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct RawUsage {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
}

#[derive(Deserialize)]
struct Message {
    content: Option<serde_json::Value>,
}

/// Parses Claude Code's `stream-json` output. Lines that are not JSON are
/// ignored. If no `result` line arrives (killed, crashed), the last assistant
/// text is used and the run counts as an error.
pub fn parse_claude_stream(output: &str) -> RunResult {
    let mut out = RunResult::default();
    let mut last_text = String::new();
    let mut saw_result = false;
    for raw in output.lines() {
        let Ok(line) = serde_json::from_str::<Line>(raw.trim()) else {
            continue;
        };
        if line.session_id.is_some() {
            out.session_id = line.session_id.clone();
        }
        if let Some(err) = &line.error {
            let msg = err
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| err.to_string());
            out.limit_reached |= mentions_limit(&msg);
            out.errors.push(msg);
        }
        match line.kind.as_str() {
            "assistant" => {
                let text = message_text(line.message.as_ref());
                if !text.is_empty() {
                    out.limit_reached |= is_claude_limit_text(&text);
                    last_text = text;
                }
            }
            "result" => {
                saw_result = true;
                let subtype = line.subtype.unwrap_or_default();
                out.is_error = line.is_error.unwrap_or(false) || subtype.starts_with("error");
                out.text = line.result.unwrap_or_default();
                out.cost_usd = line.total_cost_usd;
                out.usage = line.usage.map(|u| Usage {
                    input_tokens: u.input_tokens.unwrap_or(0),
                    output_tokens: u.output_tokens.unwrap_or(0),
                    cache_read_tokens: u.cache_read_input_tokens.unwrap_or(0),
                    cache_write_tokens: u.cache_creation_input_tokens.unwrap_or(0),
                });
                if out.is_error {
                    out.errors.push(if out.text.is_empty() {
                        subtype
                    } else {
                        out.text.clone()
                    });
                }
                out.limit_reached |= is_claude_limit_text(&out.text);
            }
            _ => {}
        }
    }
    if !saw_result {
        out.is_error = true;
        out.text = last_text;
        out.errors
            .push("no result line (the run was cut short)".into());
    }
    out
}

/// Claude Code's limit messages, e.g. "Claude AI usage limit reached|1765000000"
/// or "5-hour limit reached ∙ resets 3pm".
fn is_claude_limit_text(text: &str) -> bool {
    let first = text.lines().next().unwrap_or("").trim();
    first.len() < 200 && mentions_limit(first)
}

/// What to show live for one line of agent output: assistant text from a
/// Claude Code JSON line, nothing for other JSON lines, and plain lines as
/// they are (without Friday's own runner lines).
pub fn live_text(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.starts_with(RUNNER_MARK) {
        return None;
    }
    if trimmed.starts_with('{')
        && let Ok(parsed) = serde_json::from_str::<Line>(trimmed)
    {
        let text = message_text(parsed.message.as_ref());
        return (parsed.kind == "assistant" && !text.is_empty()).then_some(text);
    }
    Some(strip_ansi(line))
}

fn message_text(message: Option<&Message>) -> String {
    let Some(content) = message.and_then(|m| m.content.as_ref()) else {
        return String::new();
    };
    match content {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(blocks) => blocks
            .iter()
            .filter(|b| b["type"] == "text")
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

// ---------------------------------------------------------------------------
// OpenCode, Qwen Code, Gemini CLI, Ollama: plain text on stdout/stderr.

/// Lines the runner itself writes into `task.log` start with this.
const RUNNER_MARK: &str = "== friday:";

/// Removes terminal colour codes (`ESC [ ... letter`).
pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// Whether one line is an error report about a usage limit: a limit phrase,
/// or an HTTP 429 mentioned next to "error" or "status".
fn line_hits_limit(line: &str) -> bool {
    let lower = line.to_lowercase();
    mentions_limit(&lower)
        || (lower.contains("429") && (lower.contains("error") || lower.contains("status")))
}

fn is_error_line(line: &str) -> bool {
    let lower = line.trim_start().to_lowercase();
    lower.starts_with("error") || lower.starts_with("fatal") || lower.contains(" error:")
}

/// Parses a plain-text agent's output. `exited_ok` is whether the process
/// exited with status 0. Ollama is local and never reports a limit.
pub fn parse_plain(agent_id: &str, output: &str, exited_ok: bool) -> RunResult {
    let clean = strip_ansi(output).replace('\r', "");
    let lines: Vec<&str> = clean
        .lines()
        .filter(|l| !l.starts_with(RUNNER_MARK))
        .collect();
    let errors: Vec<String> = lines
        .iter()
        .filter(|l| is_error_line(l))
        .map(|l| l.trim().to_string())
        .collect();
    // Answers can talk about limits; only error lines, or a short failed
    // output, count as "the tool hit its limit".
    let limit_reached = agent_id != "ollama"
        && (errors.iter().any(|l| line_hits_limit(l))
            || (!exited_ok && lines.len() <= 5 && lines.iter().any(|l| line_hits_limit(l))));
    let mut errors = errors;
    if !exited_ok && errors.is_empty() {
        errors.push("the agent exited with an error".into());
    }
    RunResult {
        text: lines.join("\n").trim().to_string(),
        is_error: !exited_ok,
        limit_reached,
        errors,
        ..RunResult::default()
    }
}

/// Parses any catalogued agent's output by its id.
pub fn parse(agent_id: &str, output: &str, exited_ok: bool) -> RunResult {
    if agent_id == "claude-code" {
        let mut r = parse_claude_stream(output);
        r.is_error |= !exited_ok;
        return r;
    }
    parse_plain(agent_id, output, exited_ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Sample lines in Claude Code's documented stream-json shape (trimmed).
    const SUCCESS: &str = r#"{"type":"system","subtype":"init","session_id":"s-1","model":"claude-sonnet","tools":["Bash","Edit"]}
{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Working on it."},{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]},"session_id":"s-1"}
{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"index.html"}]},"session_id":"s-1"}
{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Built the site."}]},"session_id":"s-1"}
{"type":"result","subtype":"success","is_error":false,"duration_ms":5321,"num_turns":3,"result":"Built the site.","session_id":"s-1","total_cost_usd":0.0421,"usage":{"input_tokens":1200,"output_tokens":340,"cache_read_input_tokens":9000,"cache_creation_input_tokens":500}}"#;

    #[test]
    fn success_run() {
        let r = parse_claude_stream(SUCCESS);
        assert_eq!(r.text, "Built the site.");
        assert!(!r.is_error && !r.limit_reached && r.errors.is_empty());
        assert_eq!(r.cost_usd, Some(0.0421));
        assert_eq!(r.session_id.as_deref(), Some("s-1"));
        let u = r.usage.unwrap();
        assert_eq!(
            (
                u.input_tokens,
                u.output_tokens,
                u.cache_read_tokens,
                u.cache_write_tokens
            ),
            (1200, 340, 9000, 500)
        );
    }

    #[test]
    fn usage_limit_in_result() {
        for msg in [
            "Claude AI usage limit reached|1765000000",
            "5-hour limit reached ∙ resets 3pm",
            "Weekly limit reached · resets Mon 9am",
        ] {
            let out = format!(
                r#"{{"type":"result","subtype":"success","is_error":true,"result":"{msg}","session_id":"s"}}"#
            );
            let r = parse_claude_stream(&out);
            assert!(r.limit_reached, "{msg}");
            assert!(r.is_error);
        }
    }

    #[test]
    fn usage_limit_as_assistant_text_then_cut() {
        let out = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Claude AI usage limit reached|1765000000"}]}}"#;
        let r = parse_claude_stream(out);
        assert!(r.limit_reached && r.is_error);
    }

    #[test]
    fn error_subtypes() {
        let out = r#"{"type":"result","subtype":"error_max_turns","is_error":true,"session_id":"s","total_cost_usd":0.5}"#;
        let r = parse_claude_stream(out);
        assert!(r.is_error && !r.limit_reached);
        assert_eq!(r.errors, vec!["error_max_turns".to_string()]);
        assert_eq!(r.cost_usd, Some(0.5));
    }

    #[test]
    fn api_error_field_and_noise() {
        let out = "warning: not json\n\
            {\"type\":\"system\",\"subtype\":\"api_error\",\"error\":\"rate limit exceeded\"}\n\
            {\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"result\":\"ok\"}";
        let r = parse_claude_stream(out);
        assert!(r.limit_reached);
        assert_eq!(r.text, "ok");
        assert_eq!(r.errors, vec!["rate limit exceeded".to_string()]);
    }

    #[test]
    fn long_answer_mentioning_limits_is_not_a_limit() {
        let text = "Here is how rate limiting works.\nWhen the limit reached state…";
        let out =
            serde_json::json!({"type":"result","subtype":"success","is_error":false,"result":text})
                .to_string();
        assert!(!parse_claude_stream(&out).limit_reached);
    }

    #[test]
    fn empty_output_is_an_error() {
        let r = parse_claude_stream("");
        assert!(r.is_error);
        assert!(r.text.is_empty());
    }

    #[test]
    fn plain_success_strips_colours_and_runner_lines() {
        let out = "== friday: starting /bin/opencode (2 args)\n\u{1b}[32mDone:\u{1b}[0m site built\r\n== friday: exited with exit status: 0\n";
        let r = parse("opencode", out, true);
        assert_eq!(r.text, "Done: site built");
        assert!(!r.is_error && !r.limit_reached && r.errors.is_empty());
    }

    #[test]
    fn plain_limit_messages_per_tool() {
        let cases = [
            (
                "gemini-cli",
                "Error: Quota exceeded for quota metric 'Gemini requests per day'",
            ),
            (
                "gemini-cli",
                "[API Error: got status: 429 Too Many Requests]",
            ),
            (
                "qwen-code",
                "Error: Qwen OAuth quota exceeded: daily free requests used up",
            ),
            (
                "opencode",
                "Error: AI_APICallError: Rate limit exceeded for model",
            ),
            ("opencode", "error: insufficient_quota"),
        ];
        for (agent, line) in cases {
            let r = parse(agent, line, false);
            assert!(r.limit_reached, "{agent}: {line}");
            assert!(r.is_error);
        }
    }

    #[test]
    fn answer_about_limits_is_not_a_limit() {
        let out =
            "To handle a 429 status, back off and retry.\nRate limit exceeded errors are common.";
        assert!(!parse("gemini-cli", out, true).limit_reached);
    }

    #[test]
    fn ollama_never_hits_a_limit() {
        let r = parse("ollama", "Error: too many requests", false);
        assert!(!r.limit_reached && r.is_error);
    }

    #[test]
    fn failed_exit_without_message() {
        let r = parse("qwen-code", "partial output", false);
        assert!(r.is_error && !r.limit_reached);
        assert_eq!(r.errors, vec!["the agent exited with an error".to_string()]);
        assert_eq!(r.text, "partial output");
    }

    #[test]
    fn parse_routes_claude_to_stream_parser() {
        let r = parse("claude-code", SUCCESS, false);
        assert_eq!(r.text, "Built the site.");
        assert!(r.is_error);
    }

    #[test]
    fn live_text_shows_only_what_people_read() {
        assert_eq!(live_text("== friday: starting x (2 args)"), None);
        assert_eq!(live_text(r#"{"type":"system","subtype":"init"}"#), None);
        assert_eq!(
            live_text(
                r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Hi"}]}}"#
            )
            .as_deref(),
            Some("Hi")
        );
        assert_eq!(
            live_text("\u{1b}[1mplain\u{1b}[0m").as_deref(),
            Some("plain")
        );
    }

    #[test]
    fn strip_ansi_keeps_plain_text() {
        assert_eq!(strip_ansi("a\u{1b}[1;31mb\u{1b}[0mc"), "abc");
        assert_eq!(strip_ansi("héllo"), "héllo");
    }
}
