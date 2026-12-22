// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// Which timer a message is about.
enum TimerTarget: Equatable, Sendable {
    /// "the timer": fine while there is only one.
    case any
    case all
    /// "the pasta timer"
    case label(String)
    /// "the 10 minute timer"
    case duration(Double)
    /// "all except the pasta timer", "do not cancel it": ask, never guess.
    case unclear
}

/// What the user wants done with timers. `init(_:)` reads the plain phrases without the model.
enum TimerRequest: Equatable, Sendable {
    /// `seconds` is nil when the message has no usable length of time.
    case set(seconds: Double?, label: String?)
    case list(TimerTarget)
    case cancel(TimerTarget)
}

/// Phrases Friday knows by itself. Strict: whatever does not fit goes to the local model.
extension TimerRequest {
    init?(_ command: Command) {
        guard let words = TimerWords(command.raw).politeWordsRemoved(),
            let request = words.setRequest() ?? words.cancelRequest() ?? words.listRequest()
        else { return nil }
        self = request
    }
}

/// The local model's choice, corrected by the user's own words.
extension TimerRequest {
    init?(_ skill: String, _ answer: BrainAnswer) {
        let label = answer.text("label").flatMap(TimerWords.cleanLabel)
        let target = label.map(TimerTarget.label) ?? .any
        switch skill {
        case "timer_set":
            let minutes: Double? =
                switch answer.args["minutes"] {
                case .number(let number)?: number
                case .text(let text)?: Double(text)
                default: nil
                }
            self = .set(seconds: minutes.map { $0 * 60 }, label: label)
        case "timer_list": self = .list(target)
        case "timer_cancel": self = .cancel(target)
        default: return nil
        }
    }

    /// The model is weak at seconds and often drops the label, so what the message says wins.
    func corrected(by message: String) -> TimerRequest {
        let words = TimerWords(message)
        switch self {
        case .set(let guess, let label):
            let said = SpokenDuration.all(in: words.text).map(\.seconds)
            let seconds: Double? =
                switch said.count {
                case 0: guess
                case 1: said[0]
                // Two lengths of time: the model may choose between them, not invent a third.
                default: said.first { $0 == guess }
                }
            return .set(seconds: seconds, label: label)
        case .list(let guess):
            let said = words.target()
            return .list(said == .any || said == .unclear ? guess : said)
        case .cancel(let guess):
            let said = words.target()
            return .cancel(said == .any ? guess : said)
        }
    }
}

/// Reads timer phrases word by word.
struct TimerWords: Sendable {
    let text: SpokenWords
    /// Where reading starts: after "hey Friday, could you please".
    private var start = 0
    private var end: Int

    private var words: [String] { text.words }

    init(_ message: String) {
        text = SpokenWords(message)
        end = text.words.count
    }

    static let maxLabelWords = 8
    static let maxLabelLength = 60

    private static let polite = [
        "hey friday", "ok friday", "okay friday", "hi friday", "friday", "please", "can you", "could you",
        "would you", "will you", "i want you to", "i need you to", "just", "now",
    ].map(split)
    private static let politeEndings = ["please", "thanks", "thank you", "now", "friday", "sir"].map(split)
    private static let setVerbs = [
        "set up", "set", "start", "create", "make", "begin", "run", "add", "put on", "give me", "can i have", "i need",
        "i want", "i'd like", "new",
    ].map(split)
    private static let cancelVerbs = [
        "cancel", "stop", "kill", "delete", "remove", "clear", "end", "dismiss", "scrap", "turn off", "get rid of",
    ].map(split)
    private static let listOpeners = [
        "how long", "how much time", "how much longer", "how many minutes", "how many timers", "time left", "when does",
        "when will", "when is", "what timers", "which timers", "what's left", "what is left", "list", "show me", "show",
        "check", "any", "are there", "is there", "do i have", "timer status", "timers", "my timers",
    ].map(split)
    /// Questions that need no "timer" in them.
    private static let leftQuestions: Set<String> = [
        "how long is left", "how long left", "how long do i have left", "how much time is left",
        "how much time do i have left", "how much time left", "how much longer", "time left", "how long is remaining",
        "how much time is remaining", "how many minutes are left",
    ]

    private static let one: Set<String> = ["timer", "countdown"]
    private static let several: Set<String> = ["timers", "countdowns"]
    private static let articles: Set<String> = ["a", "an", "the", "my", "another", "new", "second", "me", "up"]
    private static let connectors: Set<String> = [
        "for", "of", "to", "called", "named", "labelled", "labeled", "titled", "at", "in", "lasting",
    ]
    /// Words between the opener and the timer's name that say nothing about which one.
    private static let fillers: Set<String> = [
        "a", "an", "the", "my", "me", "i", "is", "are", "on", "in", "of", "for", "left", "remaining", "until", "till",
        "do", "does", "will", "have", "has", "there", "any", "all", "every", "each", "both", "that", "this", "these",
        "those", "it", "its", "go", "goes", "going", "off", "end", "ends", "finish", "done", "ring", "running",
        "active", "current", "currently", "now", "still", "please", "with", "and", "one", "just", "to",
    ]
    private static let negations: Set<String> = [
        "except", "but", "not", "don't", "dont", "never", "besides", "without", "other", "others",
    ]
    private static let verbs = Set((setVerbs + cancelVerbs).compactMap { $0.count == 1 ? $0[0] : nil })

    private static func split(_ phrase: String) -> [String] { phrase.split(separator: " ").map(String.init) }

    /// Nil when nothing is left.
    func politeWordsRemoved() -> TimerWords? {
        var copy = self
        while let phrase = Self.polite.first(where: { copy.has($0, at: copy.start) }) { copy.start += phrase.count }
        while let phrase = Self.politeEndings.first(where: { copy.has($0, at: copy.end - $0.count) }) {
            copy.end -= phrase.count
        }
        return copy.start < copy.end ? copy : nil
    }

    private func has(_ phrase: [String], at index: Int) -> Bool {
        index >= start && index + phrase.count <= end && Array(words[index..<index + phrase.count]) == phrase
    }

    /// The index after the first of `phrases` the message starts with.
    private func after(_ phrases: [[String]]) -> Int? {
        phrases.first { has($0, at: start) }.map { start + $0.count }
    }

    private func duration(at index: Int, before limit: Int? = nil) -> SpokenDuration? {
        SpokenDuration(Array(words[..<end]), at: index).flatMap { $0.range.upperBound <= limit ?? end ? $0 : nil }
    }

    /// The words as a name for a timer; nil if they are no name.
    static func cleanLabel(_ label: String) -> String? {
        var words = label.split(whereSeparator: \.isWhitespace).map(String.init)
        for lead in ["remind me to", "me to"].map(split) where words.prefix(lead.count).map({ $0.lowercased() }) == lead
        {
            words.removeFirst(lead.count)
        }
        while let first = words.first, ["a", "an", "the", "my"].contains(first.lowercased()) { words.removeFirst() }
        while let last = words.last, one.union(several).contains(last.lowercased()) { words.removeLast() }
        let name = words.joined(separator: " ")
        guard words.count <= maxLabelWords, name.count <= maxLabelLength else { return nil }
        // "me", "10 minutes" and "5 to" name nothing.
        let says = words.contains { word in
            let word = word.lowercased()
            return !fillers.contains(word) && !connectors.contains(word) && !SpokenDuration.isNumber(word)
                && !SpokenDuration.isUnit(word) && word != "or" && word.contains(where: \.isLetter)
        }
        return says ? name : nil
    }

    private func label(_ range: Range<Int>) -> String? {
        Self.cleanLabel(text.raw[range].joined(separator: " "))
    }

    // MARK: Set

    /// "set a 10 minute timer for pasta", "timer 90 seconds", "pasta timer for half an hour".
    func setRequest() -> TimerRequest? {
        let verbEnd = after(Self.setVerbs)
        var index = verbEnd ?? start
        guard let timer = words[index..<end].firstIndex(where: Self.one.contains) else { return nil }
        var seconds: Double?
        var name: String?

        // Before the word "timer": a length of time, a name, or both.
        while index < timer, Self.articles.contains(words[index]), duration(at: index, before: timer) == nil {
            index += 1
        }
        let nameStart = index
        while index < timer {
            if let found = duration(at: index, before: timer) {
                guard seconds == nil, index == nameStart || found.range.upperBound == timer else { return nil }
                if index > nameStart {
                    // Without a verb of ours it may be another one: "pause the 10 minute timer".
                    guard verbEnd != nil, let label = nameBeforeTimer(nameStart..<index) else { return nil }
                    name = label
                }
                seconds = found.seconds
                index = found.range.upperBound
                if index < timer {
                    guard name == nil, let label = nameBeforeTimer(index..<timer) else { return nil }
                    name = label
                    index = timer
                }
            } else {
                index += 1
            }
        }
        if seconds == nil, nameStart < timer {
            // Without a verb this could be any sentence with "timer" in it.
            guard verbEnd != nil, let label = nameBeforeTimer(nameStart..<timer) else { return nil }
            name = label
        }

        // After it: "for 10 minutes", "for pasta", "called pasta", in any order.
        index = timer + 1
        while index < end {
            let connected = Self.connectors.contains(words[index])
            let first = connected ? index + 1 : index
            if let found = duration(at: first) {
                guard seconds == nil else { return nil }
                seconds = found.seconds
                index = found.range.upperBound
                // "now" may be gone already, as a polite ending.
                for word in ["from", "now", "long"] where index < end && words[index] == word { index += 1 }
            } else if seconds == nil, let minutes = SpokenDuration.bareNumber(Array(words[..<end]), at: first) {
                // "set a timer for 10": minutes, and the reply says so.
                seconds = minutes * 60
                index = end
            } else {
                guard connected || seconds != nil, first < end else { return nil }
                var stop = first + 1
                while stop < end, duration(at: stop) == nil { stop += 1 }
                let next = stop
                if stop < end, Self.connectors.contains(words[stop - 1]), stop - 1 > first { stop -= 1 }
                if ["me", "us"].contains(words[first]), stop == first + 1 {
                    index = stop
                    continue
                }
                guard connected || (stop - first <= 2 && !["and", "then"].contains(words[first])) else { return nil }
                if let label = label(first..<stop) {
                    guard name == nil else { return nil }
                    name = label
                } else if next < end || !words[first].contains(where: \.isNumber) {
                    return nil
                }
                // Else a clock time such as "5:30", which is no length of time: ask.
                index = stop
            }
        }
        // "timer" alone may be a question; "set a timer" is not.
        guard seconds != nil || verbEnd != nil else { return nil }
        return .set(seconds: seconds, label: name)
    }

    /// Stricter than a name after "for": "add 5 minutes to the pasta timer" is not a new timer.
    private func nameBeforeTimer(_ range: Range<Int>) -> String? {
        let odd = Self.connectors.union(Self.negations).union(["and", "on", "with", "how", "if", "when", "from"])
        guard range.count <= 4, odd.isDisjoint(with: words[range]) else { return nil }
        return label(range)
    }

    // MARK: Cancel and list

    /// "cancel the pasta timer", "stop all timers".
    func cancelRequest() -> TimerRequest? {
        guard let index = after(Self.cancelVerbs), let target = strictTarget(from: index) else { return nil }
        return .cancel(target)
    }

    /// "how long is left", "what timers are running", "how long is left on the pasta timer".
    func listRequest() -> TimerRequest? {
        if Self.leftQuestions.contains(words[start..<end].joined(separator: " ")) { return .list(.any) }
        guard let opener = after(Self.listOpeners) else { return nil }
        // "what timers …" has used up the word itself.
        let index = words[start..<opener].firstIndex(where: Self.several.union(Self.one).contains) ?? opener
        // "what timers do I have set"
        var copy = self
        copy.start = index
        if words[end - 1] == "set" { copy.end -= 1 }
        return copy.strictTarget(from: index).map { .list($0 == .all ? .any : $0) }
    }

    /// The timer meant, if every word from `index` on is accounted for.
    private func strictTarget(from index: Int) -> TimerTarget? {
        let kinds = Self.one.union(Self.several)
        guard let timer = words[index..<end].firstIndex(where: kinds.contains) else { return nil }
        let nameStart = nameStart(before: timer, from: index)
        guard words[index..<nameStart].allSatisfy(Self.fillers.contains) else { return nil }
        let tail = timer + 1
        if tail < end, !words[tail..<end].allSatisfy(Self.fillers.contains) {
            // "the timer for pasta"
            guard nameStart == timer, ["for", "called", "named"].contains(words[tail]), end - tail <= 5 else {
                return nil
            }
        }
        let target = target()
        return target == .unclear ? nil : target
    }

    /// Where the name or length right before the word "timer" begins.
    private func nameStart(before timer: Int, from index: Int) -> Int {
        // A length of time may hold filler words: "half an hour", "an hour and a half".
        if let found = (index..<timer).lazy.compactMap({ duration(at: $0, before: timer) }).first,
            words[found.range.upperBound..<timer].allSatisfy({ !Self.fillers.contains($0) })
        {
            return found.range.lowerBound
        }
        var first = timer
        while first > index, timer - first < 4, !Self.fillers.contains(words[first - 1]),
            !Self.verbs.contains(words[first - 1])
        {
            first -= 1
        }
        return first
    }

    /// Which timer the message names, as far as its words tell.
    func target() -> TimerTarget {
        let said = words[start..<end]
        if !Self.negations.isDisjoint(with: said) { return .unclear }
        let kinds = Self.one.union(Self.several)
        guard let timer = said.firstIndex(where: kinds.contains) else { return .any }
        let nameStart = nameStart(before: timer, from: start)
        let found = duration(at: nameStart, before: timer)
        if let label = label((found?.range.upperBound ?? nameStart)..<timer) { return .label(label) }
        if let found { return .duration(found.seconds) }
        if timer + 2 < end, ["for", "called", "named"].contains(words[timer + 1]) {
            if let found = duration(at: timer + 2), found.range.upperBound == end { return .duration(found.seconds) }
            if let label = label(timer + 2..<end) { return .label(label) }
        }
        let wantsAll = !["all", "every", "each", "both"].allSatisfy { !said.contains($0) }
        return wantsAll || (Self.several.contains(words[timer]) && !said.contains("one")) ? .all : .any
    }
}
