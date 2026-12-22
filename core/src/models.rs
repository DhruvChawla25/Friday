// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Model discovery: which models each agent can use. Parsing is separate
//! from running the tools so it can be tested without them installed.

use serde::Serialize;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Model {
    /// The agent that serves it, e.g. `ollama`, `opencode`, `claude-code`.
    pub agent: &'static str,
    /// The name to pass to the agent, e.g. `qwen2.5:7b` or `anthropic/claude-sonnet-4-5`.
    pub name: String,
    /// Size on disk, when the agent reports one (local models).
    pub size: Option<String>,
}

/// Claude Code accepts these aliases for `--model`; they always point at the latest of each family.
pub const CLAUDE_CODE_ALIASES: &[&str] = &["opus", "sonnet", "haiku"];

/// The model Friday's own brain uses first (see docs/FRIDAY_AI_DESIGN.md §7).
/// On a Mac that is Friday's own fine-tuned model, built on the Mac with MLX
/// (ai/training/README.md): scores and rounds are listed there. Untrained
/// qwen3.5:4b and qwen2.5 did far worse. Elsewhere it cannot be built, so a
/// pulled model is used. `FRIDAY_MODEL` overrides both.
#[cfg(target_os = "macos")]
pub const FRIDAY_BRAIN_DEFAULT: &str = "friday-4b";
#[cfg(not(target_os = "macos"))]
pub const FRIDAY_BRAIN_DEFAULT: &str = "qwen2.5:7b-instruct";

/// Parses `ollama list`:
/// ```text
/// NAME                   ID              SIZE      MODIFIED
/// qwen2.5:7b-instruct    845dbda0ea48    4.7 GB    2 days ago
/// ```
pub fn parse_ollama_list(text: &str) -> Vec<Model> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with("NAME"))
        .filter_map(|line| {
            let cols = split_columns(line);
            let name = cols.first()?.to_string();
            let size = cols.get(2).map(|s| s.to_string());
            Some(Model {
                agent: "ollama",
                name,
                size,
            })
        })
        .collect()
}

/// Parses `opencode models`: one `provider/model` per line; anything else is ignored.
pub fn parse_opencode_models(text: &str) -> Vec<Model> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.contains(' ') && l.contains('/'))
        .map(|l| Model {
            agent: "opencode",
            name: l.to_string(),
            size: None,
        })
        .collect()
}

/// Splits on runs of two or more spaces (how CLI tables are aligned), so
/// "4.7 GB" and "2 days ago" stay whole.
fn split_columns(line: &str) -> Vec<&str> {
    line.split("  ")
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .collect()
}

/// Runs a discovery command with a time limit so a hung tool never blocks Friday.
/// Returns stdout, or `None` if it failed or timed out.
pub fn run_with_timeout(binary: &Path, args: &[&str], limit: Duration) -> Option<String> {
    let mut child = Command::new(binary)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let mut out = String::new();
                use std::io::Read;
                child.stdout.take()?.read_to_string(&mut out).ok()?;
                return Some(out);
            }
            Ok(None) if start.elapsed() < limit => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// Every model the detected agents offer. Runs `ollama list` and `opencode models`
/// locally (each limited to 5 s); Claude Code's aliases are known without running it.
pub fn discover(agents: &[crate::agents::DetectedAgent]) -> Vec<Model> {
    let limit = Duration::from_secs(5);
    let mut models = Vec::new();
    for agent in agents {
        let Some(bin) = &agent.binary else { continue };
        match agent.id {
            "ollama" => {
                if let Some(out) = run_with_timeout(bin, &["list"], limit) {
                    models.extend(parse_ollama_list(&out));
                }
            }
            "opencode" => {
                if let Some(out) = run_with_timeout(bin, &["models"], limit) {
                    models.extend(parse_opencode_models(&out));
                }
            }
            "claude-code" => models.extend(CLAUDE_CODE_ALIASES.iter().map(|a| Model {
                agent: "claude-code",
                name: a.to_string(),
                size: None,
            })),
            _ => {}
        }
    }
    models
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ollama_list() {
        let text = "NAME                   ID              SIZE      MODIFIED\n\
                    qwen2.5:7b-instruct    845dbda0ea48    4.7 GB    2 days ago\n\
                    llama3.2:3b            a80c4f17acd5    2.0 GB    3 weeks ago\n";
        let models = parse_ollama_list(text);
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].name, "qwen2.5:7b-instruct");
        assert_eq!(models[0].size.as_deref(), Some("4.7 GB"));
        assert_eq!(models[1].name, "llama3.2:3b");
    }

    #[test]
    fn empty_ollama_list_has_no_models() {
        assert!(parse_ollama_list("NAME    ID    SIZE    MODIFIED\n").is_empty());
    }

    #[test]
    fn parses_opencode_models_and_skips_noise() {
        let text = "Available models:\nopencode/grok-code\nanthropic/claude-sonnet-4-5\n\nqwen/qwen3-coder\n";
        let names: Vec<_> = parse_opencode_models(text)
            .into_iter()
            .map(|m| m.name)
            .collect();
        assert_eq!(
            names,
            vec![
                "opencode/grok-code",
                "anthropic/claude-sonnet-4-5",
                "qwen/qwen3-coder"
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn timeout_kills_hung_tool() {
        let start = Instant::now();
        let out = run_with_timeout(Path::new("/bin/sleep"), &["10"], Duration::from_millis(200));
        assert_eq!(out, None);
        assert!(start.elapsed() < Duration::from_secs(3));
    }

    #[cfg(unix)]
    #[test]
    fn captures_output() {
        let out = run_with_timeout(Path::new("/bin/echo"), &["hello"], Duration::from_secs(2));
        assert_eq!(out.as_deref(), Some("hello\n"));
    }
}
