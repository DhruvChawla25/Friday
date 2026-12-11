// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Redaction: masks vault values and common key formats before anything is
//! written to a log, a result, a notification or the audit log.

use regex::Regex;
use std::sync::OnceLock;

/// What a masked secret is replaced with.
pub const MASK: &str = "[secret]";

/// Common key formats (OpenAI/Anthropic `sk-…`, GitHub tokens, JWTs, AWS
/// access keys, Slack tokens, Google API keys, `Bearer …` headers, PEM keys).
fn patterns() -> &'static [Regex] {
    static PATTERNS: OnceLock<Vec<Regex>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        [
            r"-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----",
            r"\bsk-[A-Za-z0-9_\-]{16,}",
            r"\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{20,}",
            r"\bgithub_pat_[A-Za-z0-9_]{20,}",
            r"\beyJ[A-Za-z0-9_\-]{8,}\.eyJ[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}",
            r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b",
            r"\bxox[abprs]-[A-Za-z0-9\-]{10,}",
            r"\bAIza[0-9A-Za-z_\-]{35}",
            r"(?i)\bbearer\s+[A-Za-z0-9._~+/\-]{16,}=*",
        ]
        .iter()
        .map(|p| Regex::new(p).expect("valid pattern"))
        .collect()
    })
}

/// Masks every vault value (4+ characters, longest first) and every known
/// key format in `text`.
pub fn redact(text: &str, vault_values: &[String]) -> String {
    let mut values: Vec<&String> = vault_values.iter().filter(|v| v.len() >= 4).collect();
    values.sort_by_key(|v| std::cmp::Reverse(v.len()));
    let mut out = text.to_string();
    for v in values {
        out = out.replace(v.as_str(), MASK);
    }
    for re in patterns() {
        out = re.replace_all(&out, MASK).into_owned();
    }
    out
}

/// True when `text` still contains something that looks like a key.
pub fn looks_secret(text: &str) -> bool {
    patterns().iter().any(|re| re.is_match(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_vault_values() {
        let vault = vec!["hunter2-long".to_string(), "abc".to_string()];
        let out = redact("pass=hunter2-long; short=abc", &vault);
        assert_eq!(
            out, "pass=[secret]; short=abc",
            "values under 4 chars are left alone"
        );
    }

    #[test]
    fn masks_known_key_formats() {
        let cases = [
            "sk-proj-AbCdEfGhIjKlMnOpQrStUv",
            "sk-ant-api03-AbCdEfGhIjKlMnOpQrSt",
            "ghp_0123456789abcdefABCDEF0123456789abcd",
            "github_pat_11ABCDEFG0123456789_abcdefghijklmnop",
            "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U",
            "AKIAIOSFODNN7EXAMPLE",
            "xoxb-123456789012-abcdefghij",
            "AIzaSyA-0123456789abcdefghijklmnopqrstu",
            "Authorization: Bearer abcdefghijklmnop0123456789",
        ];
        for key in cases {
            let out = redact(&format!("token {key} end"), &[]);
            assert!(out.contains(MASK), "{key} -> {out}");
            assert!(!looks_secret(&out), "{key} -> {out}");
            assert!(out.ends_with(" end"), "{key} -> {out}");
        }
    }

    #[test]
    fn masks_pem_private_keys() {
        let pem = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXk\n-----END OPENSSH PRIVATE KEY-----";
        assert_eq!(
            redact(&format!("key:\n{pem}\nok"), &[]),
            "key:\n[secret]\nok"
        );
    }

    #[test]
    fn leaves_ordinary_text_alone() {
        let text = "Ask the user before deploying. sk-short, ghp_x, a.b.c, task-1234";
        assert_eq!(redact(text, &[]), text);
        assert!(!looks_secret(text));
    }

    #[test]
    fn longer_values_are_masked_before_their_prefixes() {
        let vault = vec!["token".to_string(), "token-full-value".to_string()];
        assert_eq!(redact("x token-full-value y", &vault), "x [secret] y");
    }
}
