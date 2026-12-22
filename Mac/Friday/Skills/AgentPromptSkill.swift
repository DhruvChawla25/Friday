// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// "ask Claude to summarise my notes", "ask Antigravity …", "ask Stitch …".
///
/// Core copies the prompt and opens the app (core/src/agent_prompt.rs); you
/// paste it and press Send. Friday has no way to type into another app.
struct AgentPromptSkill: Skill {
    enum Agent: String, CaseIterable, Sendable {
        case claude, antigravity, stitch

        var displayName: String { rawValue.capitalized }
    }

    struct Request: Equatable, Sendable {
        var agent: Agent
        /// In your own words, with their capitals. Empty when you did not say.
        var prompt: String
        /// Queue it for the `claude` command instead of opening the app.
        var background = false
        /// You read the warning about private text and said to go on.
        var anyway = false
    }

    let name = "Ask an AI"
    let example = "ask Claude to summarise my notes"

    /// Core's reply, or nil when Core is off.
    var act: @Sendable (_ skill: String, _ args: [String: BrainAnswer.Argument]) async -> String? = {
        await Brain.live.act($0, $1)
    }

    func canHandle(_ command: Command) -> Bool { Self.parse(command) != nil }

    func handle(_ command: Command) async -> String {
        guard let request = Self.parse(command) else { return Persona.emptyCommand }
        let agent = request.agent.displayName
        guard !request.prompt.isEmpty else {
            return String(localized: "What should I ask \(agent)?", comment: "The name of an AI, e.g. Claude")
        }
        let args: [String: BrainAnswer.Argument] = [
            "agent": .text(request.agent.rawValue), "prompt": .text(request.prompt),
            "background": .flag(request.background), "anyway": .flag(request.anyway),
        ]
        return await act("ask_agent", args)
            ?? String(
                localized: "Friday Core did not answer, so I could not hand this to \(agent).",
                comment: "The name of an AI, e.g. Claude")
    }

    /// Only sentences that start by naming one of the AIs, so "ask me later"
    /// and "ask Claudia to call" are left alone.
    static func parse(_ command: Command) -> Request? {
        let opening =
            /^(?:please\s+)?(?<early>in the background,?\s+)?(?:ask|tell)\s+(?<agent>(?:claude|claud|clot|clod|cloud)(?:\s+code)?|antigravity|stitch)(?=$|[\s,:?!.])[\s,:?!.]*/
            .ignoresCase()
        guard let start = command.raw.prefixMatch(of: opening),
            // Speech recognition writes Claude as "clot" or "cloud".
            let agent = start.agent.lowercased().hasPrefix("cl") ? .claude : Agent(rawValue: start.agent.lowercased())
        else { return nil }
        var request = Request(agent: agent, prompt: "", background: start.early != nil)
        var rest = command.raw[start.range.upperBound...]
        // "anyway" and "in the background" count right after the name, in either order.
        let marker = /(?:(?<anyway>anyway)|in the background)(?=$|[\s,:])[\s,:]*/.ignoresCase()
        while let word = rest.prefixMatch(of: marker) {
            if word.anyway != nil { request.anyway = true } else { request.background = true }
            rest = rest[word.range.upperBound...]
        }
        if let tail = rest.firstMatch(of: /(?:^|[\s,]+)in the background[\s.!?]*$/.ignoresCase()) {
            request.background = true
            rest = rest[..<tail.range.lowerBound]
        }
        if let to = rest.prefixMatch(of: /to(?:\s+|$)/.ignoresCase()) { rest = rest[to.range.upperBound...] }
        request.prompt = rest.trimmingCharacters(in: .whitespacesAndNewlines)
        return request
    }
}
