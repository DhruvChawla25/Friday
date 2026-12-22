// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// The rules of a spoken conversation: Friday greets, listens, answers aloud and
/// listens again, until you press the key. Pure: events come in, effects go out.
///
/// Friday never listens while it speaks, so it cannot hear itself.
struct Conversation: Equatable {
    enum Phase: Equatable {
        case off
        case listening
        /// Running what you said.
        case thinking
        /// Talking. `thenEnds` closes the conversation afterwards.
        case speaking(thenEnds: Bool)
    }

    enum Event: Equatable {
        /// You used the talk key (or the menu, or clicked the orb).
        case toggled
        /// Words so far; you are still talking.
        case hearing(String)
        /// You finished a sentence.
        case said(String)
        case replied(String)
        case finishedSpeaking
        /// Nothing said for a long time.
        case quiet
        /// Listening is not possible; the text says why.
        case failed(String)
    }

    enum Effect: Equatable {
        case show
        case hide
        case listen
        case stopListening
        case run(String)
        case say(String)
        case stopSpeaking
    }

    static let greeting = String(localized: "Go ahead.")
    static let goodbye = String(localized: "Standing by.")
    /// Taps this soon after opening are the tail of the double-tap.
    static let settleTime: TimeInterval = 0.5

    private(set) var phase: Phase = .off
    /// The line under the orb: your words, or Friday's.
    private(set) var caption = ""
    private var openedAt: TimeInterval = -.infinity

    var isOpen: Bool { phase != .off }

    mutating func handle(_ event: Event, at time: TimeInterval) -> [Effect] {
        switch (phase, event) {
        case (.off, .toggled):
            openedAt = time
            return [.show] + speak(Self.greeting)
        case (.off, _):
            return []

        case (_, .toggled):
            guard time - openedAt >= Self.settleTime else { return [] }
            return close()

        case (.listening, .hearing(let words)):
            caption = words
            return []
        case (.listening, .said(let heard)):
            let words = SpokenNames.corrected(heard)
            caption = words
            if Self.isGoodbye(words) { return [.stopListening] + speak(Self.goodbye, thenEnds: true) }
            phase = .thinking
            return [.stopListening, .run(words)]
        case (.listening, .quiet):
            return close()

        case (.thinking, .replied(let reply)):
            let spoken = Self.spokenForm(of: reply)
            // Nothing to say: just listen again.
            return spoken.isEmpty ? listen() : speak(spoken)

        case (.speaking(let thenEnds), .finishedSpeaking):
            return thenEnds ? close() : listen()

        case (_, .failed(let reason)):
            return [.stopListening] + speak(reason, thenEnds: true)

        // Late news from a phase that is over.
        case (_, .hearing), (_, .said), (_, .quiet), (_, .replied), (_, .finishedSpeaking):
            return []
        }
    }

    private mutating func speak(_ text: String, thenEnds: Bool = false) -> [Effect] {
        phase = .speaking(thenEnds: thenEnds)
        caption = text
        return [.say(text)]
    }

    private mutating func listen() -> [Effect] {
        phase = .listening
        return [.listen]
    }

    private mutating func close() -> [Effect] {
        phase = .off
        caption = ""
        return [.stopListening, .stopSpeaking, .hide]
    }

    /// Ways to end without touching the keyboard, in English and Hindi.
    static func isGoodbye(_ words: String) -> Bool {
        let plain = words.lowercased().trimmingCharacters(in: .whitespacesAndNewlines.union(.punctuationCharacters))
        return [
            "goodbye", "good bye", "bye", "bye friday", "goodbye friday", "that's all", "that’s all", "stop listening",
            "अलविदा", "बस", "बस इतना ही",
        ].contains(plain)
    }

    /// Lists are for reading, not for listening to: say what comes before one.
    static func spokenForm(of reply: String) -> String {
        let lines = reply.split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }
        let spoken = lines.prefix { !$0.hasPrefix("•") }
        guard spoken.count < lines.count else { return spoken.joined(separator: "\n") }
        // "Command not recognised. Available commands:" loses its dangling end.
        var text = spoken.joined(separator: " ")
        if text.hasSuffix(":") {
            text = text.lastIndex(of: ".").map { String(text[...$0]) } ?? ""
        }
        return (text + " " + String(localized: "The list is in the dashboard."))
            .trimmingCharacters(in: .whitespaces)
    }
}
