// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import EventKit
import Foundation

/// What the local model asked for, before Friday checks it against what was said.
enum AgendaRequest: Equatable, Sendable {
    case events(range: String?, calendar: String?)
    case addEvent(title: String?, minutes: Int?)
    case reminders(range: String?)
    case addReminder(title: String?, due: String?)
    case complete(title: String?)

    /// Nil when `skill` is not about the calendar or reminders.
    init?(_ skill: String, _ answer: BrainAnswer) {
        switch skill {
        case "calendar_list": self = .events(range: answer.text("range"), calendar: answer.text("calendar"))
        case "calendar_add":
            var minutes: Int?
            if case .number(let number)? = answer.args["minutes"] { minutes = Int(exactly: number) }
            self = .addEvent(title: answer.text("title"), minutes: minutes)
        case "reminders_list": self = .reminders(range: answer.text("range"))
        case "reminder_add": self = .addReminder(title: answer.text("title"), due: answer.text("due"))
        case "reminder_done": self = .complete(title: answer.text("title"))
        default: return nil
        }
    }
}

/// "what's on my calendar tomorrow", "add dentist on Friday at 4pm",
/// "remind me to call the bank at 6pm", "mark call the bank as done".
struct AgendaSkill: Skill {
    let name = "Calendar"
    let example = "what's on my calendar tomorrow  ·  remind me to call the bank at 6pm"

    let store: any AgendaStoring
    var now: @Sendable () -> Date = { .now }
    var calendar = AgendaSkill.userCalendar

    static let shown = 10
    static let usualMinutes = 60

    /// Dates are read in the Gregorian calendar, with the user's own zone, words and week start.
    static var userCalendar: Calendar {
        var calendar = Calendar(identifier: .gregorian)
        calendar.locale = .autoupdatingCurrent
        calendar.timeZone = .autoupdatingCurrent
        calendar.firstWeekday = Calendar.current.firstWeekday
        return calendar
    }

    private var parser: WhenParser { WhenParser(now: now(), calendar: calendar) }

    func canHandle(_ command: Command) -> Bool { AgendaPhrases(parser: parser).parse(command.raw) != nil }

    func handle(_ command: Command) async -> String {
        guard let action = AgendaPhrases(parser: parser).parse(command.raw) else { return Persona.emptyCommand }
        return await run(action)
    }

    /// Carries out the model's answer to `said`. Times come from the user's own
    /// words, because the model gets dates wrong; a title it made up is not used.
    func perform(_ request: AgendaRequest, said: String) async -> String {
        switch request {
        case .events(let range, let provider):
            let provider = AgendaPhrases.provider(provider)
            return await list(range, said, otherwise: .day(now())) { .events($0, provider) }
        case .reminders(let range):
            return await list(range, said, otherwise: .all) { .reminders($0) }
        case .addEvent(let title, let minutes):
            var draft = AgendaPhrases.eventDraft(Words(said), parser)
            draft.title = Self.grounded(title, in: said)
            if draft.when.minutes == nil {
                let saysLength = Words(said).has(#"\b(?:hours?|hrs?|minutes?|mins?)\b"#)
                draft.when.minutes = WhenParser.mentionedMinutes(in: said) ?? (saysLength ? minutes : nil)
            }
            return await run(.addEvent(draft))
        case .addReminder(let title, let due):
            var draft = AgendaDraft(
                title: Self.grounded(title, in: said), when: parser.read(said, takesLength: false))
            // The model saw a date the rules did not: ask, rather than drop it.
            if draft.when.moment == nil, due != nil { draft.when.moment = .failure(.unknown) }
            return await run(.addReminder(draft))
        case .complete(let title):
            return await run(.complete(title ?? ""))
        }
    }

    private func list(
        _ range: String?, _ said: String, otherwise fallback: AgendaRange, _ action: (AgendaRange) -> AgendaAction
    ) async -> String {
        var read = AgendaPhrases.mentionedRange(in: said, parser)
        if read == nil, let range, range.lowercased() != "all" {
            read = AgendaPhrases.range(range, parser) ?? .failure(.unknown)
        }
        switch read ?? .success(fallback) {
        case .success(let range): return await run(action(range))
        case .failure(let doubt): return await run(.ask(doubt))
        }
    }

    /// The title, if its words are the user's. Nil sends the question back.
    static func grounded(_ title: String?, in said: String) -> String? {
        let filler: Set<String> = ["a", "an", "the", "my", "to", "with", "and", "for", "of", "at", "in", "on"]
        let words = CommandSuggester.tokens(title ?? "").filter { !filler.contains($0) }
        let spoken = Set(CommandSuggester.tokens(said))
        return !words.isEmpty && words.allSatisfy(spoken.contains) ? title : nil
    }

    // MARK: - Doing it

    private func run(_ action: AgendaAction) async -> String {
        switch action {
        case .events(let range, let provider): await listEvents(range, provider)
        case .addEvent(let draft): await addEvent(draft)
        case .reminders(let range): await listReminders(range)
        case .addReminder(let draft): await addReminder(draft)
        case .complete(let title): await complete(title)
        case .ask(let doubt): question(doubt)
        }
    }

    /// Nil when Friday may go on. macOS asks the user the first time only.
    private func refusal(_ kind: EKEntityType) async -> String? {
        switch await store.access(to: kind) {
        case .granted: return nil
        case .needsPrompt: if await store.requestAccess(to: kind) { return nil }
        case .denied: break
        }
        if kind == .reminder {
            return String(
                localized:
                    "I have no access to Reminders. Turn on Friday in System Settings → Privacy & Security → Reminders."
            )
        }
        return String(
            localized:
                "I have no full access to your calendar. Turn on Friday in System Settings → Privacy & Security → Calendars."
        )
    }

    private func listEvents(_ range: AgendaRange, _ provider: CalendarProvider?) async -> String {
        if let refusal = await refusal(.event) { return refusal }
        let calendars = await store.calendars()
        if let provider, !calendars.contains(where: { $0.provider == provider }) {
            return missing(provider, calendars)
        }
        guard let interval = interval(range) else { return question(.unknown) }
        let wanted = Set(calendars.filter { provider == nil || $0.provider == provider }.map(\.id))
        let events = await store.events(in: interval)
            // An event that ends as the day begins belongs to the day before.
            .filter { wanted.contains($0.calendarID) && $0.start < interval.end }
            .filter { $0.end > interval.start || $0.start >= interval.start }
            .sorted { ($0.start, $0.isAllDay ? 0 : 1, $0.title) < ($1.start, $1.isAllDay ? 0 : 1, $1.title) }
        let place =
            provider.map { String(localized: "your \($0.label) calendar") } ?? String(localized: "your calendar")
        guard !events.isEmpty else { return String(localized: "Nothing on \(place) \(label(range)).") }
        var isOneDay = false
        if case .day = range { isOneDay = true }
        let lines = events.map { event in
            let time = event.isAllDay ? String(localized: "all day") : "\(clock(event.start))–\(clock(event.end))"
            let day = isOneDay ? "" : shortDay(max(event.start, interval.start)) + ", "
            return "\(day)\(time): \(titled(event.title))"
        }
        return bullets(String(localized: "On \(place) \(label(range)):"), lines)
    }

    private func addEvent(_ draft: AgendaDraft) async -> String {
        guard let title = draft.title else {
            return String(localized: "What should the event be called? Say it like \"add dentist on Friday at 4pm\".")
        }
        let isAllDay = draft.when.isAllDay
        let start: Date
        switch draft.when.moment {
        case nil: return String(localized: "When is \"\(title)\"? Say it like \"add \(title) tomorrow at 4pm\".")
        case .failure(let doubt)?: return question(doubt)
        case .success(let moment)?:
            // "all day" with a clock time says two things.
            if isAllDay, moment.hasTime { return question(.conflict) }
            if !isAllDay, !moment.hasTime { return question(.noTime(day: moment.date)) }
            start = moment.date
        }
        let minutes = draft.when.minutes ?? Self.usualMinutes
        guard (1...1440).contains(minutes) else {
            return String(localized: "An event can last from 1 minute to 24 hours. How long is \"\(title)\"?")
        }
        if let refusal = await refusal(.event) { return refusal }
        let calendars = await store.calendars()
        let theirs = calendars.filter { draft.provider == nil || $0.provider == draft.provider }
        if let provider = draft.provider, theirs.isEmpty { return missing(provider, calendars) }
        let writable = theirs.filter(\.isWritable)
        guard let target = writable.first(where: \.isDefault) ?? (draft.provider == nil ? nil : writable.first) else {
            return String(localized: "There is no calendar I can add it to. Choose a default one in Calendar.")
        }
        let end = isAllDay ? start : start.addingTimeInterval(Double(minutes) * 60)
        let event = AgendaEvent(title: title, start: start, end: end, isAllDay: isAllDay, calendarID: target.id)
        do throws(AgendaFailure) { try await store.add(event) } catch {
            return String(localized: "Could not add it to your calendar: \(error.reason)")
        }
        let when =
            isAllDay
            ? String(localized: "\(day(start)), all day")
            : String(localized: "\(day(start)) at \(clock(start)) for \(length(minutes))")
        return String(localized: "Added \"\(title)\" on \(when), in the calendar \"\(target.name)\".")
    }

    private func listReminders(_ range: AgendaRange) async -> String {
        if let refusal = await refusal(.reminder) { return refusal }
        var reminders = await store.openReminders()
        if let interval = interval(range) {
            // What is overdue still has to be done today.
            let includesOverdue = range != .nextWeek && interval.contains(now())
            reminders = reminders.filter { reminder in
                guard let due = reminder.due else { return false }
                return due < interval.end && (includesOverdue || due >= interval.start)
            }
        }
        reminders.sort { ($0.due ?? .distantFuture, $0.title) < ($1.due ?? .distantFuture, $1.title) }
        let isAll = range == .all
        guard !reminders.isEmpty else {
            return isAll
                ? String(localized: "You have no open reminders.")
                : String(localized: "No reminders due \(label(range)).")
        }
        let heading =
            isAll ? String(localized: "Your open reminders:") : String(localized: "Reminders due \(label(range)):")
        return bullets(heading, reminders.map(described))
    }

    private func addReminder(_ draft: AgendaDraft) async -> String {
        guard let title = draft.title else {
            return String(localized: "What should I remind you of? Say it like \"remind me to call the bank at 6pm\".")
        }
        var due: WhenParser.Moment?
        switch draft.when.moment {
        case nil: break
        case .success(let moment)?: due = moment
        case .failure(let doubt)?: return question(doubt)
        }
        if let refusal = await refusal(.reminder) { return refusal }
        let reminder = AgendaReminder(id: "", title: title, due: due?.date, hasTime: due?.hasTime ?? false)
        do throws(AgendaFailure) { try await store.add(reminder) } catch {
            return String(localized: "Could not add the reminder: \(error.reason)")
        }
        guard let due else { return String(localized: "Added the reminder \"\(title)\", with no date.") }
        return due.hasTime
            ? String(localized: "I will remind you on \(moment(due)): \"\(title)\".")
            : String(localized: "Added the reminder \"\(title)\", due \(moment(due)).")
    }

    private func complete(_ title: String) async -> String {
        let query = CommandSuggester.tokens(title).joined(separator: " ")
        guard !["", "all", "everything", "it", "them", "that", "this"].contains(query) else {
            return String(localized: "Which reminder is done? Say it like \"mark call the bank as done\".")
        }
        if let refusal = await refusal(.reminder) { return refusal }
        let matches = matches(for: title, in: await store.openReminders())
        guard let only = matches.first else { return String(localized: "No open reminder matches \"\(title)\".") }
        guard matches.count == 1 else {
            return bullets(
                String(localized: "More than one reminder matches. Which one? Say its full name or its day."),
                matches.map(described))
        }
        do throws(AgendaFailure) { try await store.complete(only.id) } catch {
            return String(localized: "Could not mark it as done: \(error.reason)")
        }
        return String(localized: "Marked \"\(only.title)\" as done.")
    }

    /// The full name wins over a part of one; a day ("call the bank on Friday")
    /// tells apart reminders that share a name.
    private func matches(for title: String, in open: [AgendaReminder]) -> [AgendaReminder] {
        func named(_ text: String) -> [AgendaReminder] {
            let query = CommandSuggester.tokens(text)
            guard !query.isEmpty else { return [] }
            let exact = open.filter { CommandSuggester.tokens($0.title) == query }
            guard exact.isEmpty else { return exact }
            return open.filter { Set(query).isSubset(of: CommandSuggester.tokens($0.title)) }
        }
        let whole = named(title)
        guard whole.isEmpty else { return whole }
        let reading = parser.read(title, takesLength: false, allowsPast: true)
        let days: [Date]
        switch reading.moment {
        case .success(let moment)?: days = [moment.date]
        case .failure(.whichDay(let choices))?: days = choices
        default: return []
        }
        return named(reading.rest).filter { reminder in
            guard let due = reminder.due else { return false }
            if case .success(let moment)? = reading.moment, moment.hasTime { return due == moment.date }
            return days.contains { calendar.isDate(due, inSameDayAs: $0) }
        }
    }

    // MARK: - Words

    private func question(_ doubt: WhenParser.Doubt) -> String {
        switch doubt {
        case .noTime(let date):
            return String(localized: "What time on \(day(date))? Say it all again with a time, or \"all day\".")
        case .morningOrAfternoon(let hour, let minute):
            let time = minute == 0 ? "\(hour)" : "\(hour):" + (minute < 10 ? "0\(minute)" : "\(minute)")
            return String(localized: "Is that \(time) AM or \(time) PM? Say it again with am or pm.")
        case .whichDay(let days):
            let choices = days.map(day).joined(separator: String(localized: " or "))
            return String(localized: "Which day do you mean: \(choices)? Say it again with the date.")
        case .passedToday(let date):
            return String(
                localized: "\(clock(date)) has already passed today. Do you mean tomorrow? Say it again with the day.")
        case .passed(let past):
            return String(localized: "\(moment(past)) has already passed. Which day do you mean?")
        case .repeats:
            return String(
                localized: "I can only add something once, not repeating. Name one day, or set the repeat in the app.")
        case .conflict:
            return String(
                localized:
                    "I read more than one day or time in that. Say just one, and put a title that has a day in it in quotes."
            )
        case .unknown:
            return String(
                localized: "I am not sure when you mean. Say a day and time, like \"Friday at 4pm\" or \"in 2 hours\".")
        }
    }

    private func missing(_ provider: CalendarProvider, _ calendars: [AgendaCalendar]) -> String {
        let accounts = Set(calendars.map(\.account)).filter { !$0.isEmpty }.sorted().joined(separator: ", ")
        let found = accounts.isEmpty ? "" : " " + String(localized: "I found: \(accounts).")
        return String(
            localized:
                "No \(provider.label) calendar is set up on this Mac. Add the account in System Settings → Internet Accounts."
        ) + found
    }

    private func interval(_ range: AgendaRange) -> DateInterval? {
        switch range {
        case .all: return nil
        case .day(let day): return calendar.dateInterval(of: .day, for: day)
        case .thisWeek:
            // What is left of it, from this morning.
            return calendar.dateInterval(of: .weekOfYear, for: now()).map {
                DateInterval(start: calendar.startOfDay(for: now()), end: $0.end)
            }
        case .nextWeek:
            return calendar.date(byAdding: .weekOfYear, value: 1, to: now())
                .flatMap { calendar.dateInterval(of: .weekOfYear, for: $0) }
        }
    }

    private func label(_ range: AgendaRange) -> String {
        switch range {
        case .all: return ""
        case .thisWeek: return String(localized: "this week")
        case .nextWeek: return String(localized: "next week")
        case .day(let date):
            let today = calendar.startOfDay(for: now())
            switch calendar.dateComponents([.day], from: today, to: calendar.startOfDay(for: date)).day {
            case 0: return String(localized: "today")
            case 1: return String(localized: "tomorrow (\(day(date)))")
            default: return String(localized: "on \(day(date))")
            }
        }
    }

    private func described(_ reminder: AgendaReminder) -> String {
        guard let due = reminder.due else { return titled(reminder.title) }
        return "\(titled(reminder.title)) (\(moment(WhenParser.Moment(date: due, hasTime: reminder.hasTime))))"
    }

    private func bullets(_ heading: String, _ lines: [String]) -> String {
        var all = [heading] + lines.prefix(Self.shown).map { "• \($0)" }
        if lines.count > Self.shown { all.append(String(localized: "and \(lines.count - Self.shown) more.")) }
        return all.joined(separator: "\n")
    }

    /// One line, whatever the invitation put in it.
    private func titled(_ title: String) -> String {
        let line = title.split(whereSeparator: \.isWhitespace).joined(separator: " ")
        return line.isEmpty ? String(localized: "(no title)") : line
    }

    private func moment(_ moment: WhenParser.Moment) -> String {
        moment.hasTime ? String(localized: "\(day(moment.date)) at \(clock(moment.date))") : day(moment.date)
    }

    private func length(_ minutes: Int) -> String {
        Duration.seconds(minutes * 60).formatted(
            .units(allowed: [.hours, .minutes], width: .wide).locale(calendar.locale ?? .autoupdatingCurrent))
    }

    private var style: Date.FormatStyle {
        Date.FormatStyle(
            locale: calendar.locale ?? .autoupdatingCurrent, calendar: calendar, timeZone: calendar.timeZone)
    }

    private func day(_ date: Date) -> String {
        date.formatted(style.weekday(.wide).day().month(.wide).year())
    }

    private func shortDay(_ date: Date) -> String {
        date.formatted(style.weekday(.abbreviated).day().month(.abbreviated))
    }

    private func clock(_ date: Date) -> String { date.formatted(style.hour().minute()) }
}
