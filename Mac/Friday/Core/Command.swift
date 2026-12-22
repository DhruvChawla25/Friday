// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// A single instruction typed (or later, spoken) by the user.
///
/// `raw` keeps the user's original text so skills can preserve casing
/// (e.g. a fact to remember). `normalized` is lowercased, trimmed, and has
/// trailing punctuation removed, which is what skills match against.
struct Command: Sendable, Equatable {
    let raw: String
    let normalized: String
    let words: [String]

    init(_ text: String) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        raw = trimmed
        normalized =
            trimmed
            .lowercased()
            .replacingOccurrences(of: "’", with: "'")
            .trimmingCharacters(in: CharacterSet(charactersIn: "?!.,").union(.whitespaces))
        words =
            normalized
            .components(separatedBy: CharacterSet.alphanumerics.inverted)
            .filter { !$0.isEmpty }
    }

    var isEmpty: Bool { raw.isEmpty }

    /// Whether these words ask something, going by how they start or end.
    var isQuestion: Bool {
        let openers: Set = [
            "what", "whats", "why", "how", "who", "whos", "when", "where", "which", "whose", "is", "are", "was", "were",
            "do", "does", "did", "can", "could", "should", "would", "will", "explain", "define", "describe",
        ]
        return raw.hasSuffix("?") || normalized.hasPrefix("tell me ") || openers.contains(words.first ?? "")
    }

    func contains(word: String) -> Bool { words.contains(word) }

    /// Returns the user's original text that follows `prefix` (case-insensitive),
    /// with surrounding whitespace and punctuation removed. Only whole words count:
    /// "remember thatched roofs" has nothing after "remember that".
    func argument(after prefix: String) -> String? {
        guard let range = raw.range(of: prefix, options: [.caseInsensitive, .anchored]) else {
            return nil
        }
        if let next = raw[range.upperBound...].first, prefix.last?.isLetter == true, next.isLetter || next.isNumber {
            return nil
        }
        let rest = raw[range.upperBound...]
            .trimmingCharacters(in: CharacterSet(charactersIn: "?!.,:").union(.whitespaces))
        return rest.isEmpty ? nil : rest
    }
}

extension Command {
    /// The sentence without what people say around it: "Okay so, can you open
    /// Safari for me please?" is "open Safari". Every skill gets this one.
    ///
    /// Nothing inside the sentence changes. Words you dictate (a fact, a prompt)
    /// keep their ending, and so do the sentences that erase something.
    var core: Command {
        var said = raw.replacing(Self.openers, "").replacing(Self.stutter, "$1")
        // A prompt for an AI is passed on as you said it, question mark included.
        if said.matches("^(?:ask|tell(?! me\\b))\\b") { return Command(said) }
        said = said.trimmingCharacters(in: CharacterSet(charactersIn: "?!.,;").union(.whitespacesAndNewlines))
        if !said.matches(Self.keepsEnding) {
            said = said.replacing(said.matches(Self.namesDays) ? "[\\s,.!]+please$" : Self.endings, "")
        }
        return said.isEmpty ? self : Command(said)
    }

    /// "Forget everything" after "no," or "just" means "never mind", so only
    /// a polite opener may come before the words that wipe the memory.
    private static let openers =
        "^(?:(?:hey|hi|hello|friday|please|(?:can|could|would|will) you|i (?:want|need) you to|i['’]d like you to"
        + "|(?:right|ok|okay|alright|all right|yes|yeah|yep|no|nope|so|well|now(?!\\s+playing)|just|but|and|then|also"
        + "|actually|sorry|wait|um+|uh+|erm?|great|good|cool|perfect|thanks|thank you|go ahead and|i said|i meant?)"
        + "(?![\\s,.!:;]+(?:forget|wipe|clear)\\b))[\\s,.!:;]+)+"
    private static let endings =
        "(?:[\\s,.!]+(?:please|thanks|thank you|for me|right now|now|if you can)|,\\s*friday)+$"
    /// "What what time is it". Not "open open code", which means OpenCode, and
    /// not "close", so that nothing quits on a sentence that was not clear.
    private static let stutter =
        "^(what['’]?s|what|remind me|remind|remember|set|check|show|ask|play|pause)(?:[\\s,]+\\1\\b)+"
    private static let keepsEnding = "^(?:remember|forget|wipe|clear)\\b|\\bfor good\\b"
    /// Here "Friday" is a day, and "thank you" may be part of a title.
    private static let namesDays =
        "^(?:remind|add|put|book|schedule|create|set|mark|tick)\\b"
        + "|\\b(?:calendar|schedule|agenda|events?|meetings?|appointments?|reminders?)\\b"
}

/// Patterns that ignore capitals.
extension String {
    func matches(_ pattern: String) -> Bool {
        range(of: pattern, options: [.regularExpression, .caseInsensitive]) != nil
    }

    func replacing(_ pattern: String, _ replacement: String) -> String {
        replacingOccurrences(of: pattern, with: replacement, options: [.regularExpression, .caseInsensitive])
    }
}
