// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// Puts right the product names that speech recognition writes as ordinary
/// words: "clot code" is Claude Code, "a llama model" is an Ollama model.
///
/// Only for spoken words, and only where the words around the name leave no
/// doubt: "the cloud is dark" and "Quinn called me" stay as they are.
enum SpokenNames {
    static func corrected(_ heard: String) -> String {
        rules.reduce(heard) { text, rule in
            text.replacingOccurrences(
                of: rule.pattern, with: rule.name, options: [.regularExpression, .caseInsensitive])
        }
    }

    private static let end = "(?=\\s*(?:$|[.,;:?!]))"
    private static let inTerminal = "(?= (?:in|on) (?:(?:the|a|my|new) )*terminal\\b)"
    /// Nothing more follows, or only where to open it.
    private static let alone = "(?:\(end)|\(inTerminal)|(?= (?:please|now)\\b))"

    /// Applied in order; a later rule sees the names an earlier one put right.
    private static let rules: [(pattern: String, name: String)] = [
        // Claude
        ("(?<!\\bblood )\\b(?:claud|clot|clod) code\\b", "Claude Code"),
        ("(?<!\\b(?:the|my|our|your|google) )\\bcloud code\\b", "Claude Code"),
        (
            "\\b(ask|tell) (?:claud|clot|clod|cloud)"
                + "(?:\(end)|(?= (?:to|about|what|how|why|if|whether|for|anyway|in the background)\\b))",
            "$1 Claude"
        ),
        ("\\b(open|launch) (?:claud|clot|clod|cloud)\(alone)", "$1 Claude"),
        // OpenCode. "Open OpenCode" is heard as "Open, open code".
        ("\\b(open|launch|start|run|use|using|via),? open[ -]code\(alone)", "$1 OpenCode"),
        ("(^|[.,;:?!]\\s*)(open) code\(alone)", "$1$2 OpenCode"),
        // Ollama
        ("\\b(?:a|o|oh)[ -]llama (models?|terminal|server)\\b(?! (?:of|out of|made)\\b)", "Ollama $1"),
        ("\\b(open|launch|start|run|via) (?:a|o|oh)[ -]llama\(alone)", "$1 Ollama"),
        // Qwen
        ("\\b(?:quinn|quen|gwen) code\\b", "Qwen Code"),
        ("\\b(?:quinn|quen) (models?)\\b(?! material\\b)", "Qwen $1"),
        ("\\b((?:local|language|AI) models? (?:like|such as|called|named)) (?:quinn|quen|gwen)\\b", "$1 Qwen"),
        (
            "\\b(open|launch|start|run|use) (?:quinn|quen|gwen) (in|on|with|via) (?:open[ -]?code)\\b",
            "$1 Qwen $2 OpenCode"
        ),
        (
            "\\b(open|launch|start|run|use) (?:quinn|quen|gwen) (in|on|with|via) (?:(?:a|o|oh)[ -]llama|Ollama)\\b",
            "$1 Qwen $2 Ollama"
        ),
        // Realme
        ("(?<!\\blet the )\\breal[ -]?me watch\\b", "Realme Watch"),
        ("(?<!\\blet the )\\breal[ -]me phone\\b", "Realme phone"),
    ]
}
