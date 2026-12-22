// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// What the local model thinks a message means. Mirrors `Intent` in core/src/brain.rs.
struct BrainAnswer: Decodable, Equatable, Sendable {
    enum Argument: Codable, Equatable, Sendable {
        case text(String)
        case number(Double)
        case flag(Bool)
        case other

        init(from decoder: any Decoder) throws {
            let value = try decoder.singleValueContainer()
            if let flag = try? value.decode(Bool.self) {
                self = .flag(flag)
            } else if let number = try? value.decode(Double.self) {
                self = .number(number)
            } else if let text = try? value.decode(String.self) {
                self = .text(text)
            } else {
                self = .other
            }
        }

        func encode(to encoder: any Encoder) throws {
            var value = encoder.singleValueContainer()
            switch self {
            case .text(let text): try value.encode(text)
            case .number(let number): try value.encode(number)
            case .flag(let flag): try value.encode(flag)
            case .other: try value.encodeNil()
            }
        }
    }

    var intent: String
    var skill: String?
    var taskType: String?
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
    /// Something Core does, because the app's sandbox cannot.
    case core(String, [String: BrainAnswer.Argument])
    /// The calendar or Reminders. `AgendaSkill` checks it against what was said.
    case agenda(AgendaRequest)
    case say(String)
    /// The brain's own answer to a question. It is trained to pick commands and
    /// is often wrong about the world, so a general model is asked first.
    case answer(String)
    /// Work for an AI agent: put it in Core's queue. Private work stays on local models.
    case queue(isPrivate: Bool)
    /// Handled by TimerSkill, which checks it against the message itself.
    case timer(TimerRequest)
    /// Understood, but Friday has no skill for it yet.
    case notYet(String)

    /// Nil when the answer is of no use, so Friday replies as if there were no brain.
    init?(_ answer: BrainAnswer) {
        switch answer.intent {
        case "answer", "ask_user", "refuse":
            let reply = answer.reply.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !reply.isEmpty else { return nil }
            self = answer.intent == "answer" ? .answer(reply) : .say(reply)
        case "delegate": self = .queue(isPrivate: answer.taskType == "private")
        case "system_action":
            guard let skill = answer.skill, !skill.isEmpty else { return nil }
            self = Self.action(skill, answer)
        default: return nil
        }
    }

    /// The actions Core's mac_actions::perform knows. Core checks every argument.
    static let coreSkills: Set<String> = [
        "set_volume", "set_dark_mode", "set_wifi", "system_status", "lock_screen", "open_settings", "open_website",
        "open_folder", "find_file", "calculate", "convert", "set_brightness", "set_bluetooth", "set_focus", "note_add",
        // Only counts: emptying it takes your own words (TrashSkill).
        "empty_trash",
        "prioritize", "course_profile",
        "briefing", "tasks_list", "server_status", "my_app", "usage", "agents_list", "study_mode",
    ]

    /// "Tomorrow is Tuesday, 22 December 2026."
    static func day(offset: Int, from now: Date = .now) -> String? {
        guard abs(offset) <= 3660, let date = Calendar.current.date(byAdding: .day, value: offset, to: now) else {
            return nil
        }
        let day = date.formatted(.dateTime.weekday(.wide).day().month(.wide).year())
        switch offset {
        case 1: return String(localized: "Tomorrow is \(day).")
        case -1: return String(localized: "Yesterday was \(day).")
        default: return offset < 0 ? String(localized: "That was \(day).") : String(localized: "That is \(day).")
        }
    }

    private static func action(_ skill: String, _ answer: BrainAnswer) -> BrainRoute {
        let notYet = BrainRoute.notYet(skill.replacing("_", with: " "))
        func with(_ verb: String, _ argument: String) -> BrainRoute {
            answer.text(argument).map { .command("\(verb) \($0)") } ?? notYet
        }
        if coreSkills.contains(skill) { return .core(skill, answer.args) }
        if let request = AgendaRequest(skill, answer) { return .agenda(request) }
        switch skill {
        case "time": return .command("what time is it")
        case "date":
            guard case .number(let offset)? = answer.args["day_offset"], offset != 0 else {
                return .command("what day is it")
            }
            return Int(exactly: offset).flatMap { day(offset: $0) }.map(BrainRoute.say) ?? notYet
        case "app_usage": return .command("what's using my mac")
        case "running_apps": return .command("what apps are running")
        case "open_app": return with("open", "app")
        case "quit_app": return with("quit", "app")
        // Only asks: Core installs after you approve that exact file in the dashboard.
        case "install_app": return with("install", "app")
        case "media_play": return answer.text("query") == nil ? .command("play music") : .core(skill, answer.args)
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
        case "timer_set", "timer_list", "timer_cancel":
            return TimerRequest(skill, answer).map(BrainRoute.timer) ?? notYet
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

    /// Core's words for what it did, or for why it did not. Nil when Core is off.
    func act(_ skill: String, _ args: [String: BrainAnswer.Argument]) async -> String? {
        do throws(CoreLink.Failure) {
            return try CoreLink.decode(String.self, from: try await connector.send(.act(skill, args)))
        } catch {
            guard case .refused(let why) = error else { return nil }
            // The app only sends actions that its own version of Core knows.
            return why == "unknown action" ? Persona.coreIsOld : why
        }
    }

    /// A general model's answer to a question, in Core's words, with a last line
    /// that says where it came from. It is only text to show, never a command.
    /// Nil when the model does not know, or when Core is off or too old to be
    /// asked: nobody needs the reason, because Friday then offers to ask Claude.
    func answer(_ question: String) async -> String? {
        guard let data = try? await connector.send(.act("answer", ["question": .text(question)])),
            let answer = try? CoreLink.decode(String.self, from: data), !answer.isEmpty
        else { return nil }
        return answer
    }

    /// Queues work for an AI agent. Returns the task's number. Core sees only
    /// the text, and "Private" in it keeps the task off online AIs.
    func queue(_ text: String, isPrivate: Bool) async -> Int? {
        guard let data = try? await connector.send(.add(isPrivate ? "Private: \(text)" : text)),
            let task = try? CoreLink.decode(CoreTask.self, from: data)
        else { return nil }
        return task.id
    }
}
