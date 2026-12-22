// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// The days a list covers.
enum AgendaRange: Equatable, Sendable {
    case day(Date)
    case thisWeek, nextWeek
    /// Reminders only: with or without a date.
    case all
}

/// Something to put in the calendar or in Reminders, as far as it was said.
struct AgendaDraft: Equatable, Sendable {
    var title: String?
    var when: WhenParser.Reading
    var provider: CalendarProvider?
}

/// One thing Friday can do with the calendar and Reminders.
enum AgendaAction: Equatable, Sendable {
    case events(AgendaRange, CalendarProvider?)
    case addEvent(AgendaDraft)
    case reminders(AgendaRange)
    case addReminder(AgendaDraft)
    case complete(String)
    /// The day to list was not clear.
    case ask(WhenParser.Doubt)
}

/// Direct phrases, so the calendar works without the model. They are strict:
/// a sentence that does not fit completely is left to the skills after this one.
struct AgendaPhrases {
    let parser: WhenParser

    private static let polite = #"^(?:(?:can|could|would)\s+you\s+)?(?:please\s+)?"#
    private static let provider = #"(apple|icloud|google|gmail|outlook)"#
    private static let toCalendar =
        #"\s*\b(?:to|in|into|on|from)\s+(?:my\s+|the\s+)?(?:\#(provider)\s+)?calendar\b"#

    func parse(_ text: String) -> AgendaAction? {
        let words = Words(text)
        return addReminder(words) ?? complete(words) ?? reminders(words) ?? events(words) ?? addEvent(words)
    }

    // MARK: - Lists

    private func events(_ words: Words) -> AgendaAction? {
        var words = words
        let day = #"(?:(today|tomorrow)'s\s+)?"#
        let forms = [
            Self.polite + #"(?:what'?s|what\s+is|what\s+do\s+i\s+have|show(?:\s+me)?|check|read|list|tell\s+me)\s+"#
                + #"(?:(?:on|in)\s+)?(?:my\s+|the\s+)?\#(day)(?:\#(Self.provider)\s+)?"#
                + #"(?:calendars?|schedule|agenda|events|meetings)\b"#,
            #"^(?:my\s+)?\#(day)(?:\#(Self.provider)\s+)?(?:calendar|schedule|agenda)\b"#,
            #"^(?:what|which|do\s+i\s+have(?:\s+any)?|any)\s+()()(?:events?|meetings?|appointments?)\b"#
                + #"(?:\s+(?:do\s+i\s+have|have\s+i\s+got|are\s+there))?"#,
        ]
        guard let found = words.take(firstOf: forms) else { return nil }
        var provider = found[2]
        if let place = words.take(Self.toCalendar) ?? words.take(#"\b(?:in|on|from)\s+\#(Self.provider)\b"#) {
            provider = place[1] ?? provider
        }
        return range(found[1] ?? words.rest, otherwise: .day(parser.now)) { .events($0, Self.provider(provider)) }
    }

    private func reminders(_ words: Words) -> AgendaAction? {
        var words = words
        let forms = [
            Self.polite + #"(?:what\s+are|what're|show(?:\s+me)?|list|check|read|tell\s+me)\s+(?:all\s+)?(?:of\s+)?"#
                + #"(?:my\s+|the\s+)?(?:(today|tomorrow)'s\s+)?(?:open\s+)?reminders\b"#,
            #"^(?:my\s+)?()reminders\b"#,
            #"^(?:what|which|do\s+i\s+have(?:\s+any)?|any)\s+()reminders\b(?:\s+(?:do\s+i\s+have|are\s+there))?"#,
        ]
        guard let found = words.take(firstOf: forms) else { return nil }
        return range(found[1] ?? words.rest, otherwise: .all) { .reminders($0) }
    }

    /// Nil when the words are not (only) about days.
    private func range(
        _ text: String, otherwise fallback: AgendaRange, _ action: (AgendaRange) -> AgendaAction
    ) -> AgendaAction? {
        guard !text.isEmpty else { return action(fallback) }
        switch Self.range(text, parser) {
        case .success(let range)?: return action(range)
        case .failure(let doubt)?: return .ask(doubt)
        case nil: return nil
        }
    }

    static func range(_ text: String, _ parser: WhenParser) -> Result<AgendaRange, WhenParser.Doubt>? {
        var words = Words(text)
        _ = words.take(#"^\s*(?:for|on|in|during|due|coming\s+up)\s+"#)
        switch words.rest.lowercased() {
        case "this week", "this_week", "the week": return .success(.thisWeek)
        case "next week", "next_week": return .success(.nextWeek)
        default: break
        }
        let reading = parser.read(words.rest, takesLength: false, allowsPast: true)
        guard reading.rest.isEmpty, let moment = reading.moment else { return nil }
        return moment.flatMap { $0.hasTime ? .failure(.unknown) : .success(.day($0.date)) }
    }

    /// The day or week named anywhere in a sentence the model read.
    static func mentionedRange(in text: String, _ parser: WhenParser) -> Result<AgendaRange, WhenParser.Doubt>? {
        let words = Words(text)
        if words.has(#"\bthis\s+week\b"#) { return .success(.thisWeek) }
        if words.has(#"\bnext\s+week\b"#) { return .success(.nextWeek) }
        let reading = parser.read(text, takesLength: false, allowsPast: true)
        guard reading.namesDay else { return nil }
        switch reading.moment {
        case .success(let moment)?: return .success(.day(moment.date))
        case .failure(.noTime(let day))?: return .success(.day(day))
        case .failure(let doubt)?: return .failure(doubt)
        case nil: return nil
        }
    }

    static func provider(_ name: String?) -> CalendarProvider? {
        switch name?.lowercased() {
        case "apple", "icloud": .apple
        case "google", "gmail": .google
        case "outlook": .outlook
        default: nil
        }
    }

    // MARK: - Adding

    private func addEvent(_ words: Words) -> AgendaAction? {
        var words = words
        guard let verb = words.take(Self.polite + #"(add|schedule|book|put|create)\s+"#)?[1]?.lowercased() else {
            return nil
        }
        let isOther = words.has(
            #"^[\s\u0001]*(?:an?\s+|the\s+|my\s+)?(?:new\s+)?(?:notes?|timer|alarm|reminder|task|to-?do)\b"#
                + #"|\bto\s+(?:my\s+|the\s+)?(?:\w+\s+)?(?:notes?|list|playlist|queue|memory|reminders)\b"#)
        guard !isOther else { return nil }
        let isEvent = words.has(Self.toCalendar) || words.has(#"\b(?:event|meeting|appointment)\b"#)
        let draft = Self.eventDraft(words, parser)
        // "add a login page by Friday" is work, not an event: without the word
        // calendar, only a clock time makes it one.
        var hasClock = draft.when.isAllDay
        switch draft.when.moment {
        case .success(let moment)?, .failure(.passed(let moment))?: hasClock = hasClock || moment.hasTime
        case .failure(.morningOrAfternoon)?, .failure(.passedToday)?: hasClock = true
        default: break
        }
        guard isEvent || (hasClock && ["add", "schedule"].contains(verb)) else { return nil }
        return .addEvent(draft)
    }

    /// Also reads the whole sentence behind a model's answer, for its time.
    static func eventDraft(_ words: Words, _ parser: WhenParser) -> AgendaDraft {
        var words = words
        let provider = words.take(toCalendar)?[1]
        let reading = parser.read(words.text, takesLength: true)
        var title = Words(reading.rest)
        _ = title.take(
            #"^(?:an?\s+)?(?:new\s+)?(?:calendar\s+)?(?:event|meeting|appointment)\s+(?:called|named|titled)\s+"#)
        _ = title.take(#"^an?\s+"#)
        let isBare = title.has(#"^[\s\u0001]*(?:new\s+)?(?:calendar\s+)?(?:event|something|it|this)?[\s\u0001]*$"#)
        return AgendaDraft(title: isBare ? nil : title.rest, when: reading, provider: Self.provider(provider))
    }

    private func addReminder(_ words: Words) -> AgendaAction? {
        var words = words
        let toList = #"(?:add|put)\s+(.+?)\s+(?:to|in|on)\s+(?:my\s+|the\s+)?reminders(?:\s+list)?\b"#
        if let found = words.take(Self.polite + toList) {
            return .addReminder(reminderDraft((found[1] ?? "") + " " + words.rest))
        }
        let remind = #"(?:remind\s+me|(?:set|add|create|make)\s+(?:me\s+)?(?:an?\s+)?(?:new\s+)?reminder)\b"#
        // "remind me what I said" is a question.
        guard words.take(Self.polite + remind) != nil,
            !words.has(#"^[\s\u0001]*(?:what|who|whom|whose|when|where|why|how|which)\b"#)
        else { return nil }
        return .addReminder(reminderDraft(words.text))
    }

    private func reminderDraft(_ text: String) -> AgendaDraft {
        let reading = parser.read(text, takesLength: false)
        var title = Words(reading.rest)
        _ = title.take(#"^(?:to|about|that|for|of)\b"#)
        return AgendaDraft(title: title.rest.isEmpty ? nil : title.rest, when: reading)
    }

    private func complete(_ words: Words) -> AgendaAction? {
        let forms = [
            #"(?:mark|tick|check|cross)\s+(?:off\s+)?(.+?)\s+(?:as\s+)?(?:done|completed?|finished)[.!]*$"#,
            #"(?:tick|check|cross)\s+off\s+(.+)$"#,
            #"(?:tick|check|cross)\s+(.+?)\s+off[.!]*$"#,
            #"complete\s+(?:my\s+|the\s+)?(reminder\s+.+)$"#,
        ]
        for form in forms {
            var words = words
            guard let title = words.take(Self.polite + form)?[1] else { continue }
            var rest = Words(title)
            _ = rest.take(#"^(?:my\s+|the\s+)?reminder\s+(?:(?:to|about|for|called)\s+)?"#)
            return .complete(rest.rest.trimmingCharacters(in: CharacterSet(charactersIn: "\"")))
        }
        return nil
    }
}
