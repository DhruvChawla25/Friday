// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// "give me updates on the Weather Station project": Core finds the folder in
/// ~/Projects and reads where the work stands (core/src/project_status.rs).
struct ProjectSkill: Skill {
    let name = "Project"
    let example = "how is the Friday project going"

    /// Core's reply, or nil when Core is off.
    var act: @Sendable (_ skill: String, _ args: [String: BrainAnswer.Argument]) async -> String? = {
        await Brain.live.act($0, $1)
    }

    func canHandle(_ command: Command) -> Bool { Self.project(in: command) != nil }

    func handle(_ command: Command) async -> String {
        guard let project = Self.project(in: command) else { return Persona.emptyCommand }
        return await act("project_status", ["project": .text(project)])
            ?? String(localized: "Friday Core did not answer. It has to be running to read your projects.")
    }

    /// The name in one of a few whole sentences that ask about "the … project".
    static func project(in command: Command) -> String? {
        let opening =
            /^(?:(?:right|ok|okay|so|well|now|hey|friday|please|and|can you|could you)[\s,.]+)+/.ignoresCase()
        let question =
            /(?:(?:(?:give|show|tell) me )?(?:(?:an|the|any|some|all|your) )?(?:(?:latest|recent|new) )?updates? (?:on|about|for)|update me (?:on|about)|(?:(?:what is|what's|whats|give me|show me|tell me|check) )?(?:the )?(?:(?:current|latest) )?(?:status|progress) (?:of|on)|(?:how is|how's|hows)|what (?:did i last do|did i do last|was i last doing) (?:on|in|for|with)) (?:(?:the|my|our) )?/
            .ignoresCase()
        let ending =
            /\ projects?(?: (?:that |which )?(?:i|we)(?: have|'ve| am|'m)? (?:built|build|made|making|building|started|wrote)(?: (?:using|with|in)(?: \w+){1,3})?)?(?<going> (?:going|doing|coming along|getting on))?(?: (?:so far|now|right now|today|please))*$/
            .ignoresCase()

        var said = command.raw.trimmingCharacters(in: CharacterSet(charactersIn: "?!.,").union(.whitespacesAndNewlines))
            .replacingOccurrences(of: "’", with: "'")
        if let start = said.prefixMatch(of: opening) { said = String(said[start.range.upperBound...]) }
        guard let asked = said.prefixMatch(of: question), let end = said.firstMatch(of: ending),
            asked.range.upperBound < end.range.lowerBound,
            // "how is the … project going", and only that one ends so.
            asked.output.lowercased().hasPrefix("how") == (end.going != nil)
        else { return nil }
        let name = said[asked.range.upperBound..<end.range.lowerBound].trimmingCharacters(in: .whitespaces)
        let words = Command(name).words
        // "the meeting about the …", "this", "my group": not the name of a folder.
        let other: Set = [
            "about", "of", "for", "on", "in", "to", "the", "and", "or", "if", "when", "with", "this", "that", "next",
            "last", "whole", "group", "school", "my", "your", "his", "her", "their",
        ]
        return (1...6).contains(words.count) && other.isDisjoint(with: words) ? name : nil
    }
}
