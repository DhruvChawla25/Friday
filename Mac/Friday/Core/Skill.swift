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
    /// Asked only when no skill knows the command.
    var brain: Brain?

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
        if let brain, let route = await brain.route(command.raw), let reply = await follow(route, command, brain) {
            return reply
        }
        let examples = skills.map(\.example)
        let suggestion = CommandSuggester.suggest(for: text, examples: examples)
        return Persona.unrecognised(examples: examples, suggestion: suggestion)
    }

    /// Nil when it led nowhere, so the usual "not recognised" reply follows.
    func follow(_ route: BrainRoute, _ command: Command, _ brain: Brain) async -> String? {
        switch route {
        case .command(let text):
            let known = Command(text)
            // What cannot be undone takes your own words, not the model's.
            guard let skill = skill(for: known), !(skill is TrashSkill) else { return nil }
            return await skill.handle(known)
        case .core(let skill, let args): return await brain.act(skill, args)
        case .timer(let request):
            let timers = skills.lazy.compactMap { $0 as? TimerSkill }.first
            return await timers?.run(request.corrected(by: command.raw))
        case .agenda(let request):
            return await skills.lazy.compactMap { $0 as? AgendaSkill }.first?.perform(request, said: command.raw)
        case .say(let reply): return reply
        case .notYet(let what): return Persona.notYet(what)
        case .queue(let isPrivate):
            return await brain.queue(command.raw, isPrivate: isPrivate).map(Persona.queued)
        }
    }
}
