// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// What "open …" asks for, however it was said: "Right, open code in
/// terminal", "open a new terminal window", "open the Notes app".
enum OpenRequest: Equatable, Sendable {
    /// Names to try, your exact words first.
    case app([String])
    /// An AI that runs in Terminal, by its id in Core.
    case tool(String)
    case terminalWindow

    /// Speech recognition writes Claude as "clot" or "cloud", and Qwen as "Quinn".
    static let claude = "(?:claude|claud|clot|clod|cloud)"
    private static let qwen = "(?:qwen|quinn|quen)"
    private static let tools: [(id: String, name: String)] = [
        ("claude-code", "\(claude)[ -]?code"), ("qwen-code", "\(qwen)[ -]?code"),
        ("opencode", "open[ -]?code"), ("gemini-cli", "gemini cli"), ("codex", "codex(?: cli)?"),
    ]

    static func parse(_ command: Command) -> OpenRequest? {
        let said = corrected(command.core.raw)
        if let request = one(said) { return request }
        // "Leave Quinn, open OpenCode": the last part counts, but only for a
        // tool, and never inside something to remember or pass on.
        guard
            !matches(
                said,
                "^(?:remember|remind|note|add|ask|tell|write|type|say|search|if|when|how|why|don['’]t|do not|never)\\b"),
            let last = said.split(whereSeparator: { ".,;!?".contains($0) }).last,
            case .tool(let id)? = one(Command(String(last)).core.raw)
        else { return nil }
        return .tool(id)
    }

    /// Whether this names a language model, which is not an app to open.
    static func isModel(_ name: String) -> Bool {
        matches(name, "^(?:the )?(?:\(qwen)|(?:o)?llama|gemma)(?: model)?$")
    }

    private static func one(_ said: String) -> OpenRequest? {
        for tool in tools where matches(said, "^\(verb)\(tool.name)\(inTerminal)$") { return .tool(tool.id) }
        // Said aloud, "OpenCode" is written "open code".
        if matches(said, "^open[ -]?code\(inTerminal)$") { return .tool("opencode") }
        if isTerminalWindow(said) { return .terminalWindow }

        guard let start = said.range(of: "^(?:open|launch) ", options: [.regularExpression, .caseInsensitive])
        else { return nil }
        let name = String(said[start.upperBound...])
        // "Open Safari. I need to check something."
        let first = name.replacing("[.!?]\\s.*$", "")
        let ending = "(?: (?:app|application|window|please|now|for me))+$"
        let short = first.replacing("^(?:(?:open|launch|up|the|my|a|an|new|another) )+", "").replacing(ending, "")
        // "Open a new window" names no app, and "window" would find Windows App.
        if short != name, ["app", "application", "window", "tab", "one"].contains(short.lowercased()) { return nil }
        // "The Unarchiver" before "Unarchiver".
        var names = [name]
        for other in [first.replacing(ending, ""), short] where !other.isEmpty && !names.contains(other) {
            names.append(other)
        }
        return .app(names)
    }

    /// "Open Safari, no, open Notes" and "open Safari, sorry, Notes" ask for Notes.
    private static func corrected(_ said: String) -> String {
        said.replacing(
            "^(open|launch)\\s.*[,.]\\s*(?:(?:no|sorry|wait|actually|i meant?|make that)\\b[\\s,.]*)+"
                + "(?:(?:open|launch)\\s+)?(?=\\S)",
            "$1 ")
    }

    private static let verb =
        "(?:(?:open|launch|start|run|use) (?:up )?|(?:use|run|open) (?:it|that|this) (?:via|with|in|using) )"
    private static let inTerminal = "(?: (?:in|on) (?:(?:the|a|my|new) )*terminal(?: window)?)?"

    private static func isTerminalWindow(_ said: String) -> Bool {
        let words = Set(Command(said).words)
        let all: Set = [
            "open", "launch", "start", "a", "an", "the", "my", "in", "new", "another", "window", "tab", "terminal",
        ]
        return words.contains("terminal") && words.isSubset(of: all)
            && !words.isDisjoint(with: ["new", "another", "window", "tab"])
    }

    private static func matches(_ text: String, _ pattern: String) -> Bool {
        text.matches(pattern)
    }
}
