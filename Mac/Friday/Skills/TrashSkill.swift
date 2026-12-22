// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

extension CoreLink.Request {
    /// Your own words, for Core to compare with its sentence (core/src/trash.rs).
    static func emptyTrash(_ words: String) -> Self { Self(op: "trash.empty", request: words) }
}

/// "empty the trash" says what is in it; only the full sentence empties it.
///
/// It cannot be undone, so the sentence counts only when you typed or said it:
/// `SkillRegistry` never hands this skill a command the model chose.
struct TrashSkill: Skill {
    let name = "Trash"
    let example = "empty the trash"

    /// The same words are in core/src/trash.rs.
    static let sentence = "empty the trash for good"

    private static let askPhrases: Set<String> = [
        "empty trash", "empty the trash", "empty my trash", "what's in the trash", "what is in the trash",
    ]

    /// A little longer than Core gives Finder.
    var connector: any CoreConnecting = CoreConnector(timeout: 35)

    func canHandle(_ command: Command) -> Bool {
        command.normalized == Self.sentence || Self.askPhrases.contains(command.normalized)
    }

    func handle(_ command: Command) async -> String {
        let confirmed = command.normalized == Self.sentence
        do throws(CoreLink.Failure) {
            let request: CoreLink.Request = confirmed ? .emptyTrash(command.normalized) : .act("empty_trash", [:])
            return try CoreLink.decode(String.self, from: try await connector.send(request))
        } catch {
            if case .refused(let why) = error { return why }
            return confirmed
                ? String(localized: "Friday Core did not answer. Look in the Trash to see whether it was emptied.")
                : String(localized: "Friday Core did not answer, and I cannot see the Trash without it.")
        }
    }
}
