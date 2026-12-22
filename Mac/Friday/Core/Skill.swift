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

    /// Whether these words are a command of their own, not an answer to a question.
    func isCommand(_ said: Command) -> Bool {
        let command = said.core
        if command.normalized == "help" { return true }
        guard let skill = skill(for: command) else { return false }
        // "Open the login page and fix the button" is work to pass on, not the name of an app.
        if skill is OpenAppSkill, case .app(let names)? = OpenRequest.parse(command) {
            return Command(names.last ?? "").words.count <= 3
        }
        return !(skill is QuitAppSkill) || command.words.count <= 4
    }

    func respond(to text: String) async -> String {
        let command = Command(text)
        guard !command.isEmpty else { return Persona.emptyCommand }
        let core = command.core
        if core.normalized == "help" {
            return Persona.help(examples: skills.map(\.example))
        }
        if let skill = skill(for: core) {
            if let opener = skill as? OpenAppSkill, let brain {
                if let reply = await opener.open(core) { return reply }
                // Not an app: "open my downloads folder", "open Bluetooth settings".
                if case .core(let action, let args)? = await brain.route(command.raw),
                    let reply = await brain.act(action, args)
                {
                    return reply
                }
                return opener.notFound(core)
            }
            return await skill.handle(core)
        }
        let suggestion = CommandSuggester.suggest(for: text, examples: skills.map(\.example))
        if let brain {
            let route = await brain.route(command.raw)
            if let route, let reply = await follow(route, command, brain) { return reply }
            var isLongGuess = false
            if case .command? = route { isLongGuess = command.words.count >= 4 }
            if isLongGuess || command.isQuestion {
                if let answer = await brain.answer(command.raw) { return answer }
                if isLongGuess || suggestion == nil { return Persona.offerToAskClaude }
            }
        }
        return Persona.unrecognised(examples: skills.map(\.example), suggestion: suggestion)
    }

    /// Nil when it led nowhere, so the usual "not recognised" reply follows.
    func follow(_ route: BrainRoute, _ command: Command, _ brain: Brain) async -> String? {
        switch route {
        case .command(let text):
            let known = Command(text)
            // What cannot be undone takes your own words, not the model's.
            guard let skill = skill(for: known), !(skill is TrashSkill) else { return nil }
            // Nor does it choose an app to quit that you did not name.
            if skill is QuitAppSkill, Set(known.words.dropFirst()).isDisjoint(with: command.words) { return nil }
            if skill is MediaSkill, !Self.soundsLikeMedia(command) { return nil }
            // A long sentence is rarely about an app, so a wrong name there is the model's guess.
            if let opener = skill as? OpenAppSkill, command.words.count > 6 { return await opener.open(known) }
            return await skill.handle(known)
        case .core(let skill, let args): return await brain.act(skill, args)
        case .timer(let request):
            let timers = skills.lazy.compactMap { $0 as? TimerSkill }.first
            return await timers?.run(request.corrected(by: command.raw))
        case .agenda(let request):
            return await skills.lazy.compactMap { $0 as? AgendaSkill }.first?.perform(request, said: command.raw)
        case .say(let reply): return reply
        case .answer(let reply):
            // "How are you" is for Friday itself.
            guard command.isQuestion, Set(command.words).isDisjoint(with: ["you", "your", "friday"]) else {
                return reply
            }
            return await brain.answer(command.raw) ?? reply
        case .notYet("web search"): return Persona.offerInsteadOfSearch
        case .notYet(let what): return Persona.notYet(what)
        case .queue(let isPrivate):
            return await brain.queue(command.raw, isPrivate: isPrivate).map(Persona.queued)
        }
    }

    /// The model sometimes hears "the question I asked before" as "previous song".
    private static func soundsLikeMedia(_ command: Command) -> Bool {
        let media: Set = [
            "song", "songs", "track", "music", "video", "audio", "spotify", "youtube", "playlist", "album", "tune",
            "play", "playing", "pause", "resume", "skip", "next", "previous", "listening",
        ]
        return command.words.count <= 4 || !media.isDisjoint(with: command.words)
    }
}
