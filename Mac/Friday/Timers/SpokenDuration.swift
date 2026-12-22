// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// A message cut into words, with "10-minute", "1h30m" and "1½" taken apart.
struct SpokenWords: Sendable {
    /// As the user wrote them, so a label keeps its capitals.
    let raw: [String]
    /// Lowercased, for matching.
    let words: [String]

    init(_ text: String) {
        var text = text.replacing("\u{2019}", with: "'").replacing("\u{2212}", with: "-")
        for (sign, plain) in ["½": " 1/2", "¼": " 1/4", "¾": " 3/4"] { text.replace(sign, with: plain) }
        text.replace(/(\d),(\d{3})(?!\d)/) { "\($0.1)\($0.2)" }
        // "-5" is a negative number; any other dash only joins words.
        text.replace(/(^|\s)-(?=\d)/) { "\($0.1)minus " }
        text.replace(/[-–—]/, with: " ")
        let unit = /(\d)(hours?|hrs?|h|minutes?|mins?|m|seconds?|secs?|s)(?=[\d\s.,;:!?]|$)/.ignoresCase()
        text.replace(unit) { "\($0.1) \($0.2) " }
        let edges = CharacterSet.punctuationCharacters.union(.symbols)
        raw = text.split(whereSeparator: \.isWhitespace)
            .map { $0.trimmingCharacters(in: edges) }
            .filter { !$0.isEmpty }
        words = raw.map { $0.lowercased() }
    }
}

/// Finds lengths of time in the user's own words: "90 seconds", "half an hour",
/// "an hour and a half". The local model is unreliable at this, above all with seconds.
struct SpokenDuration: Equatable, Sendable {
    /// May be zero or negative ("-5 minutes"); whoever uses it checks the limits.
    let seconds: Double
    /// The words it was read from.
    let range: Range<Int>

    /// Every separate length of time in the message.
    static func all(in text: SpokenWords) -> [SpokenDuration] {
        var found: [SpokenDuration] = []
        var index = 0
        while index < text.words.count {
            if let duration = SpokenDuration(text.words, at: index) {
                found.append(duration)
                index = duration.range.upperBound
            } else {
                index += 1
            }
        }
        return found
    }

    /// The length of time that starts at `start`, or nil.
    init?(_ words: [String], at start: Int) {
        let reader = Reader(words: words)
        let isNegative = ["minus", "negative"].contains(reader[start])
        guard let first = reader.part(at: isNegative ? start + 1 : start) else { return nil }
        var total = first.value * first.unit
        var unit = first.unit
        var end = first.end
        while true {
            let next = reader[end] == "and" ? end + 1 : end
            if let part = reader.part(at: next), part.unit < unit {
                (total, unit, end) = (total + part.value * part.unit, part.unit, part.end)
            } else if [3600, 60].contains(unit), let (value, after) = reader.number(at: next), value < 60,
                [nil, "for", "timer", "countdown"].contains(reader[after])
            {
                // "1 hour 15" means minutes, "5 minutes 30" means seconds.
                (total, end) = (total + value * unit / 60, after)
                break
            } else {
                break
            }
        }
        seconds = isNegative ? -total : total
        range = start..<end
    }

    /// A number without a unit that ends the message, as in "set a timer for 10".
    static func bareNumber(_ words: [String], at start: Int) -> Double? {
        guard let (value, end) = Reader(words: words).number(at: start), end == words.count else { return nil }
        return value
    }

    static func isNumber(_ word: String) -> Bool { Reader(words: [word]).number(at: 0) != nil }
    static func isUnit(_ word: String) -> Bool { Reader.units[word] != nil }

    private struct Reader {
        let words: [String]

        static let units: [String: Double] = [
            "s": 1, "sec": 1, "secs": 1, "second": 1, "seconds": 1,
            "m": 60, "min": 60, "mins": 60, "minute": 60, "minutes": 60,
            "h": 3600, "hr": 3600, "hrs": 3600, "hour": 3600, "hours": 3600,
            "day": 86400, "days": 86400, "week": 604_800, "weeks": 604_800,
        ]
        static let small: [String: Double] = [
            "zero": 0, "one": 1, "two": 2, "three": 3, "four": 4, "five": 5, "six": 6, "seven": 7, "eight": 8,
            "nine": 9, "ten": 10, "eleven": 11, "twelve": 12, "thirteen": 13, "fourteen": 14, "fifteen": 15,
            "sixteen": 16, "seventeen": 17, "eighteen": 18, "nineteen": 19,
        ]
        static let tens: [String: Double] = [
            "twenty": 20, "thirty": 30, "forty": 40, "fifty": 50, "sixty": 60, "seventy": 70, "eighty": 80,
            "ninety": 90,
        ]

        subscript(index: Int) -> String? { words.indices.contains(index) ? words[index] : nil }

        func skip(_ word: String, at index: Int) -> Int { self[index] == word ? index + 1 : index }
        func skipArticle(at index: Int) -> Int { ["a", "an"].contains(self[index]) ? index + 1 : index }

        /// One amount with its unit: "10 minutes", "half an hour", "an hour and a half".
        func part(at start: Int) -> (value: Double, unit: Double, end: Int)? {
            guard var (value, index) = amount(at: start) else { return nil }
            if let more = andAFraction(at: index) { (value, index) = (value + more.value, more.end) }
            guard let name = self[index], let unit = Self.units[name] else { return nil }
            // One letter is a unit only after digits: "10 m", never "ten s".
            if name.count == 1, self[index - 1]?.last?.isNumber != true { return nil }
            index += 1
            // "a second timer" is another timer, not a very short one.
            if name == "second", ["a", "an"].contains(self[start]), ["timer", "countdown"].contains(self[index]) {
                return nil
            }
            if let more = andAFraction(at: index), Self.units[self[more.end] ?? ""] == nil {
                (value, index) = (value + more.value, more.end)
            }
            return (value, unit, index)
        }

        private func amount(at start: Int) -> (Double, Int)? {
            let index = skipArticle(at: start)
            switch self[index] {
            case "half": return (0.5, skipArticle(at: index + 1))
            case "quarter": return (0.25, skipArticle(at: skip("of", at: index + 1)))
            case "couple": return (2, skip("of", at: index + 1))
            default: break
            }
            if self[start] == "three", self[start + 1] == "quarters" {
                return (0.75, skipArticle(at: skip("of", at: start + 2)))
            }
            if let (value, end) = number(at: start) {
                // "1/2 an hour"
                return (value, value < 1 ? skipArticle(at: skip("of", at: end)) : end)
            }
            return index > start ? (1, index) : nil
        }

        /// "and a half", "and a quarter".
        private func andAFraction(at start: Int) -> (value: Double, end: Int)? {
            guard self[start] == "and" else { return nil }
            let index = skipArticle(at: start + 1)
            switch self[index] {
            case "half": return (0.5, index + 1)
            case "quarter": return (0.25, index + 1)
            default: return nil
            }
        }

        /// "10", "1.5", "2 1/2", "twenty five", "a hundred and twenty".
        func number(at start: Int) -> (Double, Int)? {
            if let whole = digits(at: start) {
                if let part = fraction(at: start + 1) { return (whole + part, start + 2) }
                return (whole, start + 1)
            }
            if let part = fraction(at: start) { return (part, start + 1) }
            if let hundred = hundreds(at: start) {
                let rest = skip("and", at: hundred.end)
                guard let (value, end) = belowHundred(at: rest) else { return (hundred.value, hundred.end) }
                return (hundred.value + value, end)
            }
            return belowHundred(at: start)
        }

        private func hundreds(at start: Int) -> (value: Double, end: Int)? {
            guard self[start + 1] == "hundred", let word = self[start] else { return nil }
            guard let count = word == "a" ? 1 : Self.small[word] else { return nil }
            return (count * 100, start + 2)
        }

        private func belowHundred(at index: Int) -> (Double, Int)? {
            guard let word = self[index] else { return nil }
            if let value = Self.small[word] { return (value, index + 1) }
            guard let ten = Self.tens[word] else { return nil }
            if let one = Self.small[self[index + 1] ?? ""], (1...9).contains(one) { return (ten + one, index + 2) }
            return (ten, index + 1)
        }

        private func digits(at index: Int) -> Double? {
            // Not everything `Double` accepts: no "nan", "1e9" or "0x10".
            guard let word = self[index], word.allSatisfy({ $0.isASCII && ($0.isNumber || $0 == ".") }) else {
                return nil
            }
            return Double(word)
        }

        private func fraction(at index: Int) -> Double? {
            guard let parts = self[index]?.split(separator: "/", omittingEmptySubsequences: false), parts.count == 2,
                let top = Int(parts[0]), let bottom = Int(parts[1]), top > 0, bottom > top
            else { return nil }
            return Double(top) / Double(bottom)
        }
    }
}
