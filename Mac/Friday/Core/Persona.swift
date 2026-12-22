// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// Friday's voice: factual, brief, no emotion, no small talk.
/// All user-facing fixed strings live here so the tone stays consistent.
/// They are `String(localized:)`, so Localizable.xcstrings lists every one for translation.
enum Persona {
    static let greeting = String(localized: "Friday online. Type a command or say \"help\".")
    static let emptyCommand = String(localized: "No command received.")

    static func help(examples: [String]) -> String {
        String(localized: "Available commands:") + "\n" + examples.map { "• \($0)" }.joined(separator: "\n")
    }

    static func unrecognised(examples: [String], suggestion: String? = nil) -> String {
        if let suggestion {
            return String(
                localized: "Command not recognised. Did you mean \"\(suggestion)\"?",
                comment: "The suggestion is a command Friday knows, e.g. \"open Safari\"")
        }
        return String(localized: "Command not recognised.") + " " + help(examples: examples)
    }

    static func notYet(_ what: String) -> String {
        String(localized: "I understood, but I cannot do that yet: \(what).", comment: "A skill name, e.g. set volume")
    }

    static let offerToAskClaude = String(localized: "I did not understand that. Should I ask Claude?")
    static let offerInsteadOfSearch = String(localized: "I cannot search the web. Should I ask Claude?")
    static let coreIsOld = String(
        localized: "Friday Core is older than this app and does not know that yet. Run Scripts/core-agent.sh on.")

    static func queued(_ task: Int) -> String {
        String(localized: "That needs an AI agent. It is in the queue as task \(task), not started yet.")
    }

    static let memoryDisabled = String(localized: "Memory is off. Enable it in Settings to store facts.")
    static let memorySaved = String(localized: "Saved to memory.")
    static let memoryEmpty = String(localized: "Memory is empty.")
    static let memoryWiped = String(localized: "Memory wiped.")
    static let memoryWriteFailed = String(localized: "Could not write to the memory file.")
    static let rememberWhat = String(
        localized: "Specify what to remember, e.g. \"remember my work email is the one ending in .co\".")

    static func blocked(_ app: String) -> String {
        String(localized: "\(app) is blocked by Friday's privacy rules.", comment: "The app name, e.g. Instagram")
    }
}
