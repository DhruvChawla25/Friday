// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// One capability of Friday. Skills are small, independent, and testable.
protocol Skill: Sendable {
    /// Short identifier shown in help output.
    var name: String { get }
    /// An example command, shown when Friday does not understand something.
    var example: String { get }
    /// Whether this skill should handle the command.
    func canHandle(_ command: Command) -> Bool
    /// Produces Friday's reply.
    func handle(_ command: Command) async -> String
}

/// Routes a command to the first skill that can handle it.
struct SkillRegistry: Sendable {
    let skills: [any Skill]

    /// The skill that will handle `command`: the first one that accepts it.
    func skill(for command: Command) -> (any Skill)? {
        skills.first { $0.canHandle(command) }
    }

    func respond(to text: String) async -> String {
        let command = Command(text)
        guard !command.isEmpty else { return Persona.emptyCommand }
        if command.normalized == "help" {
            return Persona.help(examples: skills.map(\.example))
        }
        if let skill = skill(for: command) {
            return await skill.handle(command)
        }
        let examples = skills.map(\.example)
        let suggestion = CommandSuggester.suggest(for: text, examples: examples)
        return Persona.unrecognised(examples: examples, suggestion: suggestion)
    }
}
