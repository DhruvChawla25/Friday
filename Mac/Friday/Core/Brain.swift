// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// What the local model thinks a message means. Mirrors `Intent` in core/src/brain.rs.
struct BrainAnswer: Decodable, Equatable, Sendable {
    /// Arguments are text, numbers or booleans; only text ones are used so far.
    enum Argument: Decodable, Equatable, Sendable {
        case text(String)
        case other

        init(from decoder: any Decoder) throws {
            let text = try? decoder.singleValueContainer().decode(String.self)
            self = text.map(Argument.text) ?? .other
        }
    }

    var intent: String
    var skill: String?
    var args: [String: Argument]
    var reply: String

    /// One line, so an argument cannot smuggle in anything but words.
    func text(_ name: String) -> String? {
        guard case .text(let value)? = args[name] else { return nil }
        let line = value.split(whereSeparator: \.isWhitespace).joined(separator: " ")
        return line.isEmpty ? nil : line
    }
}

/// What Friday does with that. The model only picks from this list; every
/// action still runs through Friday's own skills and their rules.
enum BrainRoute: Equatable, Sendable {
    /// Run this command, in words Friday's skills know.
    case command(String)
    case say(String)
    /// Work for an AI agent: put it in Core's queue.
    case queue
    /// Understood, but Friday has no skill for it yet.
    case notYet(String)

    /// Nil when the answer is of no use, so Friday replies as if there were no brain.
    init?(_ answer: BrainAnswer) {
        switch answer.intent {
        case "answer", "ask_user", "refuse":
            let reply = answer.reply.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !reply.isEmpty else { return nil }
            self = .say(reply)
        case "delegate": self = .queue
        case "system_action":
            guard let skill = answer.skill, !skill.isEmpty else { return nil }
            self = Self.action(skill, answer)
        default: return nil
        }
    }

    private static func action(_ skill: String, _ answer: BrainAnswer) -> BrainRoute {
        let notYet = BrainRoute.notYet(skill.replacing("_", with: " "))
        func with(_ verb: String, _ argument: String) -> BrainRoute {
            answer.text(argument).map { .command("\(verb) \($0)") } ?? notYet
        }
        switch skill {
        case "time": return .command("what time is it")
        case "date": return answer.args["day_offset"] == nil ? .command("what day is it") : notYet
        case "running_apps": return .command("what apps are running")
        case "open_app": return with("open", "app")
        case "quit_app": return with("quit", "app")
        case "media_play": return answer.args["query"] == nil ? .command("play music") : notYet
        case "media_pause": return .command("pause music")
        case "media_next": return .command("next song")
        case "media_previous": return .command("previous song")
        case "now_playing": return .command("what's playing")
        case "whatsapp_unread": return .command("check whatsapp")
        case "memory_add": return with("remember", "text")
        case "memory_list": return .command("list memory")
        // Never on a guess: you have to say it yourself.
        case "memory_wipe": return .say(String(localized: "To erase everything I remember, say \"wipe memory\"."))
        case "capture": return .command(answer.text("area") == "selection" ? "snip" : "screenshot")
        default: return notYet
        }
    }
}

/// Asks Core's local model about messages Friday's own skills do not know.
struct Brain: Sendable {
    let connector: any CoreConnecting

    /// Its own connection with a longer wait: a local model needs seconds, and
    /// the task list must not wait for it.
    static let live = Brain(connector: CoreConnector(timeout: 30))

    /// Nil when Core or the model is off, or it did not understand either.
    func route(_ text: String) async -> BrainRoute? {
        guard let data = try? await connector.send(.ask(text)),
            let answer = try? CoreLink.decode(BrainAnswer.self, from: data)
        else { return nil }
        return BrainRoute(answer)
    }

    /// Queues work for an AI agent. Returns the task's number.
    func queue(_ text: String) async -> Int? {
        guard let data = try? await connector.send(.add(text)),
            let task = try? CoreLink.decode(CoreTask.self, from: data)
        else { return nil }
        return task.id
    }
}
