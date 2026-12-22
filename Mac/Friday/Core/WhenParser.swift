// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// Finds the day and time in plain English ("on Friday at 4pm", "in 2 hours").
/// Pure rules with an injected clock: the same words always mean the same
/// moment, and anything with two meanings is a `Doubt` to ask about, not a guess.
struct WhenParser: Sendable {
    let now: Date
    /// Gregorian, in the user's time zone.
    let calendar: Calendar

    struct Moment: Equatable, Sendable {
        var date: Date
        /// False when only a day was named; `date` is then the start of it.
        var hasTime: Bool
    }

    /// Why the words do not settle on one moment.
    enum Doubt: Error, Equatable, Sendable {
        /// A day (or "tomorrow morning") without a clock time.
        case noTime(day: Date)
        /// "at 4": morning or afternoon?
        case morningOrAfternoon(hour: Int, minute: Int)
        /// "next Friday", or "Friday" on a Friday.
        case whichDay([Date])
        /// Only a time was named, and it is behind us today.
        case passedToday(Date)
        case passed(Moment)
        /// "every Monday": Friday adds single events and reminders only.
        case repeats
        /// Two days or two times.
        case conflict
        /// It names a time in words Friday does not know.
        case unknown
    }

    struct Reading: Equatable, Sendable {
        /// The words that are not about time: the title.
        var rest: String
        /// Nil when no day or time was named.
        var moment: Result<Moment, Doubt>?
        var minutes: Int?
        var isAllDay = false
        /// Whether a day was said, not just a time.
        var namesDay = false
    }

    static let connector = #"(?:\b(?:on|at|by|for|from|due|starting|around)\s+)*"#
    private static let weekdays = ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"]
    private static let months = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"]
    private static let month =
        "(jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?"
        + "|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)"
    private static let numbers: [String: Double] = [
        "a": 1, "an": 1, "one": 1, "two": 2, "three": 3, "four": 4, "five": 5, "six": 6, "seven": 7, "eight": 8,
        "nine": 9, "ten": 10, "eleven": 11, "twelve": 12, "fifteen": 15, "twenty": 20, "thirty": 30,
        "forty-five": 45, "forty": 40, "ninety": 90,
    ]
    private static let number =
        #"(?:\d{1,4}(?:\.\d+)?|forty-five|forty|fifteen|twenty|thirty|ninety|eleven|twelve|one|two|three|four|five"#
        + "|six|seven|eight|nine|ten|an?)"
    private static let hoursUnit = #"\s*-?(?:hours?|hrs?|h)\b"#
    private static let minutesUnit = #"\s*-?(?:minutes?|mins?|m)\b"#
    private static let length =
        #"(half an hour|\#(number)\#(hoursUnit)\s+and\s+a\s+half\b|\#(number)\s+and\s+a\s+half\s+hours?\b"#
        + #"|\#(number)\#(hoursUnit)(?:\s+(?:and\s+)?\#(number)\#(minutesUnit))?|\#(number)\#(minutesUnit))"#
    private static let clock = #"(\d{1,2})(?:[:.](\d{2}))?\s*(am|pm)?"#
    private static let hour = "([01]?[0-9]|2[0-3]|eleven|twelve|one|two|three|four|five|six|seven|eight|nine|ten)"

    // MARK: - Reading a sentence

    /// - Parameters:
    ///   - takesLength: "for 30 minutes" is how long it lasts (an event), not part of the title (a reminder).
    ///   - allowsPast: for looking back, never for adding.
    func read(_ text: String, takesLength: Bool, allowsPast: Bool = false) -> Reading {
        var words = Words(text)
        // Quotes keep a title such as "Friday Night Lights" out of the reading.
        let quoted = words.take(#""([^"]+)""#)?[1]
        let repeats = words.has(
            #"\b(?:every|each)\s+(?:other\s+|\#(Self.number)\s+)?(?:day|week|month|year|hour|minute|morning|afternoon"#
                + #"|evening|night|(?:sun|mon|tues|wednes|thurs|fri|satur)day)s?\b"#
                + #"|\b(?:daily|weekly|monthly|yearly)\b(?=\s*$|\s+(?:at|on|from)\b)"#)
        var reading = Reading(rest: "")
        reading.isAllDay = words.take(#"\b(?:for\s+)?(?:the\s+)?(?:whole|all)[- ]day(?:\s+long)?\b"#) != nil

        var days: [Result<Date, Doubt>] = []
        var clocks: [Clock] = []
        var instants: [Date] = []
        takeISO(&words, &days, &clocks, &instants)
        if takesLength {
            takeSpan(&words, &clocks, &reading)
            if let found = words.take(#"\bfor\s+"# + Self.length), let length = found[1] {
                reading.minutes = Self.minutes(in: length)
            }
        }
        for pattern in [#"\bin\s+"# + Self.length, Self.length + #"\s+from\s+now\b"#] {
            while let found = words.take(pattern), let length = found[1] {
                if let minutes = Self.minutes(in: length) {
                    instants.append(now.addingTimeInterval(Double(minutes) * 60))
                }
            }
        }
        var part = takeDays(&words, &days)
        if let found = words.take(
            #"(?:\u0001\s*|\b(?:in\s+the|this)\s+|\u0001\s*in\s+the\s+)(morning|afternoon|evening|night)\b"#
                + #"(?=\s*(?:$|[,\u0001]|(?:at|from|by|for|to|around)\b|\d))"#)
        {
            part = found[1]
        } else if words.take(#"\bat\s+night\b"#) != nil {
            part = "night"
        }
        takeClocks(&words, &clocks)

        reading.namesDay = !days.isEmpty || !instants.isEmpty
        let isVague = quoted == nil && words.has(Self.vague)
        reading.rest = quoted ?? words.rest
        if repeats {
            reading.moment = .failure(.repeats)
        } else if isVague {
            reading.moment = .failure(.unknown)
        } else {
            reading.moment = settle(days, clocks, instants, part: part, allowsPast: allowsPast)
        }
        return reading
    }

    /// A length named anywhere: "a two hour lab session".
    static func mentionedMinutes(in text: String) -> Int? {
        var words = Words(text)
        _ = words.take(#"\bin\s+"# + length)
        return words.take(#"\b"# + length).flatMap { $0[1] }.flatMap(minutes(in:))
    }

    /// Words about time that no rule above took. Better to ask than to put them in a title.
    private static let vague =
        #"\b(?:next|this|coming|last)\s+(?:week|month|year|weekend)\b|\bmidnight\b|\blater\b"#
        + #"|\b(?:on|at|by|before|after|over|for)\s+(?:the\s+)?(?:weekend|christmas|new\s+year|easter|diwali|holi|eid)\b"#
        + #"|\b(?:by|at|before)\s+the\s+end\s+of\b|\bin\s+(?:a\s+(?:few|couple)|the\s+next|\d+)\b[^\u0001]*"#
        + #"\b(?:minutes?|hours?|days?|weeks?|months?|years?)\b"#
        + #"|\b(?:before|after|until|till|between|since)\s*\u0001|\bweeks?\s+(?:from|after)\b|\bday\s+(?:after|before)\b"#

    // MARK: - Settling on one moment

    private func settle(
        _ days: [Result<Date, Doubt>], _ clocks: [Clock], _ instants: [Date], part: String?, allowsPast: Bool
    ) -> Result<Moment, Doubt>? {
        do throws(Doubt) {
            if let instant = instants.first {
                guard instants.count == 1, days.isEmpty, clocks.isEmpty, part == nil else { throw .conflict }
                return .success(try checked(Moment(date: instant, hasTime: true), allowsPast: allowsPast))
            }
            var named: Date?
            for day in days {
                let date = try day.get()
                if let named, named != date { throw .conflict }
                named = date
            }
            guard clocks.count <= 1 else { throw .conflict }
            let today = calendar.startOfDay(for: now)
            guard let clock = clocks.first else {
                if part != nil { throw .noTime(day: named ?? today) }
                guard let named else { return nil }
                return .success(try checked(Moment(date: named, hasTime: false), allowsPast: allowsPast))
            }
            let time = try clock.time(part: part)
            guard let date = moment(on: named ?? today, time.hour, time.minute) else { throw .unknown }
            if named == nil, date <= now, !allowsPast { throw .passedToday(date) }
            return .success(try checked(Moment(date: date, hasTime: true), allowsPast: allowsPast))
        } catch {
            return .failure(error)
        }
    }

    private func checked(_ moment: Moment, allowsPast: Bool) throws(Doubt) -> Moment {
        let isPast = moment.hasTime ? moment.date <= now : moment.date < calendar.startOfDay(for: now)
        if isPast, !allowsPast { throw .passed(moment) }
        return moment
    }

    /// Nil for a time the clocks skip that day.
    private func moment(on day: Date, _ hour: Int, _ minute: Int) -> Date? {
        var parts = calendar.dateComponents([.year, .month, .day], from: day)
        parts.hour = hour
        parts.minute = minute
        guard let date = calendar.date(from: parts) else { return nil }
        let found = calendar.dateComponents([.day, .hour, .minute], from: date)
        return found.day == parts.day && found.hour == hour && found.minute == minute ? date : nil
    }

    /// Nil for a day that does not exist, such as 30 February.
    private func day(_ year: Int, _ month: Int, _ day: Int) -> Date? {
        guard let date = calendar.date(from: DateComponents(year: year, month: month, day: day)) else { return nil }
        let found = calendar.dateComponents([.year, .month, .day], from: date)
        return found.year == year && found.month == month && found.day == day ? date : nil
    }

    // MARK: - Days

    private func takeISO(
        _ words: inout Words, _ days: inout [Result<Date, Doubt>], _ clocks: inout [Clock], _ instants: inout [Date]
    ) {
        let pattern =
            Self.connector + #"\b(\d{4})-(\d{2})-(\d{2})(?:(?:t|\s+(?:at\s+)?)(\d{2}):(\d{2})(?::\d{2}(?:\.\d+)?)?"#
            + #"(z|[+-]\d{2}:?\d{2})?)?(?![\d-])"#
        while let found = words.take(pattern) {
            let date = found[1...3].compactMap { $0.flatMap { Int($0) } }
            guard date.count == 3, let day = day(date[0], date[1], date[2]) else {
                days.append(.failure(.unknown))
                continue
            }
            guard let hour = found[4].flatMap({ Int($0) }), let minute = found[5].flatMap({ Int($0) }) else {
                days.append(.success(day))
                continue
            }
            guard let zone = found[6] else {
                days.append(.success(day))
                clocks.append(Clock(hour: hour, minute: minute, half: nil, is24Hour: true))
                continue
            }
            var there = calendar
            let digits = zone.filter(\.isNumber).compactMap(\.wholeNumberValue)
            let minutes = digits.count == 4 ? digits[0] * 600 + digits[1] * 60 + digits[2] * 10 + digits[3] : 0
            guard hour < 24, minute < 60,
                let offset = TimeZone(secondsFromGMT: (zone.hasPrefix("-") ? -60 : 60) * minutes)
            else {
                days.append(.failure(.unknown))
                continue
            }
            there.timeZone = offset
            let parts = DateComponents(year: date[0], month: date[1], day: date[2], hour: hour, minute: minute)
            if let instant = there.date(from: parts) { instants.append(instant) }
        }
    }

    /// Returns the part of the day that "tonight" names.
    private func takeDays(_ words: inout Words, _ days: inout [Result<Date, Doubt>]) -> String? {
        let today = calendar.startOfDay(for: now)
        func offset(_ count: Int, _ unit: Calendar.Component = .day) -> Result<Date, Doubt> {
            calendar.date(byAdding: unit, value: count, to: today).map { .success($0) } ?? .failure(.unknown)
        }
        var part: String?
        while let found = words.take(#"\bin\s+(\#(Self.number))\s+(day|week|month)s?\b(?:'s?\s+time)?"#) {
            guard let count = found[1].flatMap(Self.value), let whole = Int(exactly: count) else {
                days.append(.failure(.unknown))
                continue
            }
            switch found[2]?.lowercased() {
            case "week": days.append(offset(whole * 7))
            case "month": days.append(offset(whole, .month))
            default: days.append(offset(whole))
            }
        }
        while words.take(Self.connector + #"(?:\bthe\s+)?\bday\s+after\s+tomorrow\b(?!'s)"#) != nil {
            days.append(offset(2))
        }
        while let found = words.take(Self.connector + #"\b(today|tonight|tomorrow|yesterday)\b(?!'s)"#) {
            switch found[1]?.lowercased() {
            case "tomorrow": days.append(offset(1))
            case "yesterday": days.append(offset(-1))
            case "tonight":
                part = "night"
                days.append(offset(0))
            default: days.append(offset(0))
            }
        }
        if words.has(#"\bthis\s+(?:morning|afternoon|evening)\b(?!'s)"#) { days.append(offset(0)) }
        takeDates(&words, &days)
        let weekday =
            #"(?:\b(this|next|coming)\s+)?\b(sunday|monday|tuesday|wednesday|thursday|friday|saturday)\b(?!'s)"#
        while let found = words.take(Self.connector + #"(?:the\s+)?"# + weekday) {
            days.append(self.weekday(found[2], found[1], today))
        }
        let short = #"\b(?:on|by|(this|next|coming))\s+(sun|mon|tues?|wed|thu(?:rs?)?|fri|sat)\b(?!['-])"#
        while let found = words.take(short) { days.append(self.weekday(found[2], found[1], today)) }
        return part
    }

    /// "25 December", "Dec 25th 2027", "25/12", "on the 25th".
    private func takeDates(_ words: inout Words, _ days: inout [Result<Date, Doubt>]) {
        let suffix = #"(?:st|nd|rd|th)?"#
        let year = #"(?:,?\s+(\d{4})\b(?!:))?"#
        let dayFirst = #"(?:the\s+)?\b(\d{1,2})\#(suffix)\s+(?:of\s+)?\#(Self.month)\b"# + year
        let monthFirst = #"\b\#(Self.month)\s+(?:the\s+)?(\d{1,2})\#(suffix)\b(?!\s*(?:am|pm|:|\.\d))"# + year
        // "Friday, 25 December": the comma goes with the date.
        while let found = words.take(Self.connector + dayFirst) {
            days.append(date(day: found[1], month: found[2], year: found[3]))
        }
        while let found = words.take(Self.connector + monthFirst) {
            days.append(date(day: found[2], month: found[1], year: found[3]))
        }
        let slashes = #"\b(\d{1,2})/(\d{1,2})"#
        for pattern in [
            Self.connector + slashes + #"/(\d{4}|\d{2})\b"#, #"\b(?:on|by|for|due)\s+"# + slashes + #"\b(?!/)()"#,
        ] {
            while let found = words.take(pattern) { days.append(numeric(found)) }
        }
        while let found = words.take(#"\b(?:on|by|for|due)\s+the\s+(\d{1,2})(?:st|nd|rd|th)\b"#) {
            days.append(dayOfMonth(found[1].flatMap { Int($0) } ?? 0))
        }
    }

    private func date(day number: String?, month name: String?, year: String?) -> Result<Date, Doubt> {
        guard let number = number.flatMap({ Int($0) }), let name,
            let month = Self.months.firstIndex(of: String(name.lowercased().prefix(3)))
        else { return .failure(.unknown) }
        return date(number, month + 1, year: year.flatMap { Int($0) })
    }

    /// Without a year: the next time that date comes round.
    private func date(_ number: Int, _ month: Int, year: Int?) -> Result<Date, Doubt> {
        if let year { return day(year, month, number).map { .success($0) } ?? .failure(.unknown) }
        let thisYear = calendar.component(.year, from: now)
        let next = [thisYear, thisYear + 1].lazy.compactMap { day($0, month, number) }
            .first { $0 >= calendar.startOfDay(for: now) }
        return next.map { .success($0) } ?? .failure(.unknown)
    }

    /// 25/12 can only be December. 5/1 is May in one country and January in another.
    private func numeric(_ found: [String?]) -> Result<Date, Doubt> {
        guard let first = found[1].flatMap({ Int($0) }), let second = found[2].flatMap({ Int($0) }) else {
            return .failure(.unknown)
        }
        let year = found[3].flatMap { Int($0) }.map { $0 < 100 ? 2000 + $0 : $0 }
        let readings = [(first, second), (second, first)].compactMap { try? date($0.0, $0.1, year: year).get() }
        switch Set(readings).count {
        case 0: return .failure(.unknown)
        case 1: return .success(readings[0])
        default: return .failure(.whichDay(readings))
        }
    }

    private func dayOfMonth(_ number: Int) -> Result<Date, Doubt> {
        let today = calendar.dateComponents([.year, .month], from: now)
        guard let year = today.year, let month = today.month else { return .failure(.unknown) }
        let next = (0...2).lazy.compactMap { ahead -> Date? in
            let index = month - 1 + ahead
            return day(year + index / 12, index % 12 + 1, number)
        }
        .first { $0 >= calendar.startOfDay(for: now) }
        return next.map { .success($0) } ?? .failure(.unknown)
    }

    private func weekday(_ name: String?, _ which: String?, _ today: Date) -> Result<Date, Doubt> {
        guard let name = name?.lowercased(), let index = Self.weekdays.firstIndex(where: { $0.hasPrefix(name) }) else {
            return .failure(.unknown)
        }
        let ahead = (index + 1 - calendar.component(.weekday, from: now) + 7) % 7
        func later(_ days: Int) -> Date { calendar.date(byAdding: .day, value: days, to: today) ?? today }
        switch which?.lowercased() {
        case "this": return .success(later(ahead))
        case "coming": return .success(later(ahead == 0 ? 7 : ahead))
        case "next":
            if ahead == 0 { return .success(later(7)) }
            // On a Saturday "next Friday" is plain; on a Wednesday people mean either one.
            let isNextWeek = !calendar.isDate(later(ahead), equalTo: now, toGranularity: .weekOfYear)
            return isNextWeek ? .success(later(ahead)) : .failure(.whichDay([later(ahead), later(ahead + 7)]))
        default: return ahead == 0 ? .failure(.whichDay([today, later(7)])) : .success(later(ahead))
        }
    }

    // MARK: - Times

    struct Clock: Equatable {
        var hour: Int
        var minute: Int
        /// "am" or "pm", when said.
        var half: String?
        /// 16:00 and 04:00 need no am or pm.
        var is24Hour = false

        /// "in the evening" settles "at 8" as well as "pm" does.
        func time(part: String?) throws(Doubt) -> (hour: Int, minute: Int) {
            guard minute < 60, hour < 24 else { throw .unknown }
            if is24Hour || hour == 0 || hour > 12 {
                guard half == nil else { throw .unknown }
                return (hour, minute)
            }
            let implied: String? =
                switch part?.lowercased() {
                case "morning": hour == 12 ? nil : "am"
                case "afternoon": "pm"
                case "evening", "night": (5...11).contains(hour) ? "pm" : nil
                default: nil
                }
            if let half, let implied, half != implied { throw .conflict }
            guard let half = half ?? implied else { throw .morningOrAfternoon(hour: hour, minute: minute) }
            return (hour % 12 + (half == "pm" ? 12 : 0), minute)
        }
    }

    private static func clock(_ hour: String?, _ minute: String?, _ half: String?) -> Clock? {
        guard let hour, let number = value(hour).flatMap({ Int(exactly: $0) }) else { return nil }
        return Clock(
            hour: number, minute: minute.flatMap { Int($0) } ?? 0, half: half?.lowercased(),
            is24Hour: half == nil && minute != nil && hour.count == 2 && hour.hasPrefix("0"))
    }

    /// "from 4 to 5pm" gives a start and a length.
    private func takeSpan(_ words: inout Words, _ clocks: inout [Clock], _ reading: inout Reading) {
        let to = #"\s*(?:to|till|until|-|–)\s*"#
        let spans = [
            #"\bfrom\s+"# + Self.clock + to + Self.clock + #"\b"#,
            #"(?:\bat\s+)?\b"# + Self.clock + to + #"(\d{1,2})(?:[:.](\d{2}))?\s*(am|pm)\b"#,
        ]
        for pattern in spans {
            guard let found = words.take(pattern), var start = Self.clock(found[1], found[2], found[3]),
                var end = Self.clock(found[4], found[5], found[6])
            else { continue }
            if start.half == nil, !start.is24Hour, start.hour <= 12 { start.half = end.half }
            if end.half == nil, !end.is24Hour, end.hour <= 12 { end.half = start.half }
            clocks.append(start)
            guard let from = try? start.time(part: nil), let until = try? end.time(part: nil) else { return }
            let minutes = (until.hour - from.hour) * 60 + until.minute - from.minute
            // "from 11 to 1pm": which 11? Two times make it a question.
            if minutes > 0 { reading.minutes = minutes } else { clocks.append(end) }
            return
        }
    }

    private func takeClocks(_ words: inout Words, _ clocks: inout [Clock]) {
        func add(_ pattern: String, _ make: ([String?]) -> Clock?) {
            while let found = words.take(pattern) {
                if let clock = make(found) { clocks.append(clock) }
            }
        }
        add(Self.connector + #"\b(half|quarter)\s+(past|to)\s+\#(Self.hour)\b\s*(am|pm)?\b"#) { found in
            guard var clock = Self.clock(found[3], nil, found[4]) else { return nil }
            clock.minute = found[1]?.lowercased() == "half" ? 30 : 15
            // "half to 4" is not a time.
            if found[2]?.lowercased() == "to" {
                guard clock.minute == 15, clock.hour > 1, clock.hour < 12 else {
                    return Clock(hour: 99, minute: 0, half: nil)
                }
                clock.hour -= 1
                clock.minute = 45
            }
            return clock
        }
        add(Self.connector + #"\b(\d{1,2})(?:[:.](\d{2}))?\s*(am|pm)\b"#) { Self.clock($0[1], $0[2], $0[3]) }
        add(Self.connector + #"\b(\d{1,2}):(\d{2})\b"#) { Self.clock($0[1], $0[2], nil) }
        add(Self.connector + #"\b(?:noon|midday)\b"#) { _ in Clock(hour: 12, minute: 0, half: "pm") }
        // A bare number is a time only after "at", and only if no clearer time was said:
        // "meet at 10 Downing Street at 4pm".
        guard clocks.isEmpty else { return }
        for pattern in [
            Self.connector + #"\b\#(Self.hour)\s*o'?\s?clock\b\s*(am|pm)?"#,
            #"\b(?:at|by|around)\s+\#(Self.hour)\b(?![:/%])"#,
            #"\u0001\s*,?\s*\#(Self.hour)\s*$"#,
        ] {
            if let found = words.take(pattern), let clock = Self.clock(found[1], nil, found.count > 2 ? found[2] : nil)
            {
                clocks.append(clock)
                return
            }
        }
    }

    // MARK: - Numbers

    private static func value(_ word: String) -> Double? { numbers[word.lowercased()] ?? Double(word) }

    private static func minutes(in length: String) -> Int? {
        if length.lowercased() == "half an hour" { return 30 }
        var words = Words(length)
        var total = words.take(#"\band\s+a\s+half\b"#) == nil ? 0.0 : 30
        if let hours = words.take("(\(number))(?:\\s*\\u0001)?\(hoursUnit)")?[1].flatMap(value) { total += hours * 60 }
        if let minutes = words.take("(\(number))\(minutesUnit)")?[1].flatMap(value) { total += minutes }
        return total >= 1 ? Int(total.rounded()) : nil
    }
}

/// A sentence being read. Each phrase that is taken leaves a mark, so the
/// words around it do not run together and later rules can see where it was.
struct Words {
    private(set) var text: String

    init(_ text: String) {
        self.text =
            text
            .map { $0.isWhitespace || $0 == "\u{1}" ? " " : String($0) }.joined()
            .replacing("’", with: "'").replacing("‘", with: "'").replacing("“", with: "\"").replacing("”", with: "\"")
            .replacingOccurrences(
                of: #"\b([ap])\.\s?m\b\.?"#, with: "$1m", options: [.regularExpression, .caseInsensitive])
    }

    func has(_ pattern: String) -> Bool {
        text.range(of: pattern, options: [.regularExpression, .caseInsensitive]) != nil
    }

    /// Removes the first match and returns its groups (0 is the whole match).
    mutating func take(_ pattern: String) -> [String?]? {
        guard let regex = try? NSRegularExpression(pattern: pattern, options: .caseInsensitive),
            let match = regex.firstMatch(in: text, range: NSRange(text.startIndex..., in: text)),
            let whole = Range(match.range, in: text), !whole.isEmpty
        else { return nil }
        let groups = (0..<match.numberOfRanges).map { index in
            Range(match.range(at: index), in: text).map { String(text[$0]) }.flatMap { $0.isEmpty ? nil : $0 }
        }
        text.replaceSubrange(whole, with: " \u{1} ")
        return groups
    }

    /// Takes the first of `patterns` that fits.
    mutating func take(firstOf patterns: [String]) -> [String?]? {
        for pattern in patterns {
            if let found = take(pattern) { return found }
        }
        return nil
    }

    /// What is left, as one tidy line.
    var rest: String {
        text.split { $0.isWhitespace || $0 == "\u{1}" }.joined(separator: " ")
            .replacing(" ,", with: ",")
            .trimmingCharacters(in: CharacterSet(charactersIn: " ,.;:!?-"))
    }
}
