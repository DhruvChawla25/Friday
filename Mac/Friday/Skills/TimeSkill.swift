// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// Answers "what time is it", "what's the date", "what day is it".
struct TimeSkill: Skill {
    let name = "Time"
    let example = "what time is it"

    var now: @Sendable () -> Date = { .now }
    var locale: Locale = .autoupdatingCurrent
    var timeZone: TimeZone = .autoupdatingCurrent

    func canHandle(_ command: Command) -> Bool {
        asksTime(command) || asksDate(command)
    }

    func handle(_ command: Command) async -> String {
        let date = now()
        var lines: [String] = []
        if asksTime(command) {
            let style = Date.FormatStyle(date: .omitted, time: .shortened, locale: locale, timeZone: timeZone)
            lines.append("It is \(date.formatted(style)).")
        }
        if asksDate(command) {
            let style = Date.FormatStyle(date: .complete, time: .omitted, locale: locale, timeZone: timeZone)
            lines.append("Today is \(date.formatted(style)).")
        }
        return lines.joined(separator: " ")
    }

    private func asksTime(_ command: Command) -> Bool {
        questions(in: command).contains { $0.contains("time") }
    }

    private func asksDate(_ command: Command) -> Bool {
        questions(in: command).contains { !$0.isDisjoint(with: ["date", "day", "today", "todays"]) }
    }

    /// The sentences that ask for the time or the date and nothing else, as words.
    /// "What time is my exam" and "I had a great time" are not for this skill.
    private func questions(in command: Command) -> [Set<String>] {
        let known: Set = [
            "what", "whats", "which", "s", "is", "it", "the", "time", "date", "day", "today", "todays", "now", "right",
            "current", "currently", "exact", "exactly", "and", "of", "week",
        ]
        // "Remember my exam. What day? Today." is a fact.
        guard command.words.first != "remember" else { return [] }
        return command.normalized.split { ".?!".contains($0) }.compactMap { sentence in
            let asked = Command(String(sentence)).core.normalized
                .replacing("^(?:(?:do you know|tell me|give me|show me|say|check)\\s+)+", "")
            let words = Command(asked).words
            // "It is time" is no question.
            guard let first = words.first, !["is", "it", "day", "of"].contains(first) else { return nil }
            return known.isSuperset(of: words) ? Set(words) : nil
        }
    }
}
