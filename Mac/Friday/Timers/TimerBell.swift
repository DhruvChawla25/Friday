// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import AppKit

/// What happens when a timer ends: a short system sound and a line in the log,
/// spoken if replies are spoken. Nothing pops up and no permission is needed.
@MainActor
struct TimerBell {
    /// Later than this, the reply says when the timer really ended (the Mac was asleep or Friday was closed).
    static let lateAfter: TimeInterval = 60

    var now: () -> Date = { .now }
    var locale: Locale = .autoupdatingCurrent
    var timeZone: TimeZone = .autoupdatingCurrent
    var playSound: () -> Void = { NSSound(named: "Glass")?.play() }
    /// Lets the sound ring out, so it does not cover the first words.
    var pause: () async -> Void = { try? await Task.sleep(for: .seconds(1)) }
    /// Adds the line to the assistant's log and reads it out.
    let announce: (String) -> Void

    func ring(_ ended: [RunningTimer]) async {
        playSound()
        await pause()
        announce(ended.map(message).joined(separator: " "))
    }

    func message(for timer: RunningTimer) -> String {
        let name = TimerSkill.describe(timer, locale: locale)
        let line: String
        if now().timeIntervalSince(timer.end) > Self.lateAfter {
            let style = Date.FormatStyle(date: .omitted, time: .shortened, locale: locale, timeZone: timeZone)
            line = String(
                localized: "\(name) ended at \(timer.end.formatted(style)).",
                comment: "Which timer, e.g. the pasta timer, then a clock time")
        } else {
            line = String(localized: "\(name) is done.", comment: "Which timer, e.g. the pasta timer")
        }
        return line.prefix(1).uppercased() + line.dropFirst()
    }
}
