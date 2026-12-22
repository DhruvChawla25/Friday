// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import EventKit

/// Whose calendar it is. Google and Outlook reach the Mac through the accounts
/// added in System Settings → Internet Accounts; Friday never talks to them.
enum CalendarProvider: String, Equatable, Sendable, CaseIterable {
    case apple, google, outlook

    var label: String {
        switch self {
        case .apple: "Apple"
        case .google: "Google"
        case .outlook: "Outlook"
        }
    }

    /// Google accounts are plain CalDAV to macOS, so their name is the only clue.
    /// Nil when nothing says whose it is.
    static func of(account: String, type: EKSourceType, calendar: String) -> CalendarProvider? {
        if type == .exchange { return .outlook }
        if let named = named(in: account) { return named }
        if type == .local || type == .birthdays || type == .mobileMe || account.lowercased().contains("icloud") {
            return .apple
        }
        return named(in: calendar)
    }

    private static func named(in text: String) -> CalendarProvider? {
        let text = text.lowercased()
        if ["google", "gmail"].contains(where: text.contains) { return .google }
        let microsoft = ["outlook", "hotmail", "office 365", "office365", "microsoft", "exchange", "@live."]
        return microsoft.contains(where: text.contains) ? .outlook : nil
    }
}

struct AgendaCalendar: Equatable, Sendable {
    var id: String
    var name: String
    /// The account as macOS shows it, e.g. "iCloud".
    var account: String
    var provider: CalendarProvider?
    var isWritable = true
    /// Where macOS puts new events.
    var isDefault = false
}

struct AgendaEvent: Equatable, Sendable {
    var title: String
    var start: Date
    var end: Date
    var isAllDay = false
    var calendarID: String
}

struct AgendaReminder: Equatable, Sendable {
    var id: String
    var title: String
    var due: Date?
    /// False when it is due on a day, at no set time.
    var hasTime = false
}

struct AgendaFailure: Error, Equatable {
    let reason: String
}

/// The user's events and reminders. A protocol, so tests never touch the real ones.
/// There is no way to delete or edit here, on purpose.
@MainActor
protocol AgendaStoring: Sendable {
    func access(to kind: EKEntityType) -> CalendarSource.Access
    func requestAccess(to kind: EKEntityType) async -> Bool
    func calendars() -> [AgendaCalendar]
    func events(in interval: DateInterval) -> [AgendaEvent]
    func add(_ event: AgendaEvent) throws(AgendaFailure)
    /// Every reminder that is not done.
    func openReminders() async -> [AgendaReminder]
    /// Adds to the default list. The new reminder's `id` is ignored.
    func add(_ reminder: AgendaReminder) throws(AgendaFailure)
    func complete(_ id: String) throws(AgendaFailure)
}

@MainActor
final class EventKitAgenda: AgendaStoring {
    /// Made on first use, so starting Friday touches nothing.
    private lazy var store = EKEventStore()

    func access(to kind: EKEntityType) -> CalendarSource.Access {
        CalendarSource.Access(EKEventStore.authorizationStatus(for: kind))
    }

    func requestAccess(to kind: EKEntityType) async -> Bool {
        switch kind {
        case .event: (try? await store.requestFullAccessToEvents()) ?? false
        case .reminder: (try? await store.requestFullAccessToReminders()) ?? false
        @unknown default: false
        }
    }

    func calendars() -> [AgendaCalendar] {
        let preferred = store.defaultCalendarForNewEvents?.calendarIdentifier
        return store.calendars(for: .event).map { calendar in
            let account = calendar.source?.title ?? ""
            return AgendaCalendar(
                id: calendar.calendarIdentifier, name: calendar.title, account: account,
                provider: .of(account: account, type: calendar.source?.sourceType ?? .local, calendar: calendar.title),
                isWritable: calendar.allowsContentModifications,
                isDefault: calendar.calendarIdentifier == preferred)
        }
    }

    func events(in interval: DateInterval) -> [AgendaEvent] {
        let predicate = store.predicateForEvents(withStart: interval.start, end: interval.end, calendars: nil)
        return store.events(matching: predicate).filter { $0.status != .canceled }.map {
            AgendaEvent(
                title: $0.title ?? "", start: $0.startDate, end: $0.endDate, isAllDay: $0.isAllDay,
                calendarID: $0.calendar?.calendarIdentifier ?? "")
        }
    }

    func add(_ event: AgendaEvent) throws(AgendaFailure) {
        guard let calendar = store.calendar(withIdentifier: event.calendarID) else {
            throw AgendaFailure(reason: String(localized: "That calendar is gone."))
        }
        let new = EKEvent(eventStore: store)
        new.title = event.title
        new.startDate = event.start
        new.endDate = event.end
        new.isAllDay = event.isAllDay
        new.calendar = calendar
        do { try store.save(new, span: .thisEvent, commit: true) } catch {
            throw AgendaFailure(reason: error.localizedDescription)
        }
    }

    func openReminders() async -> [AgendaReminder] {
        let predicate = store.predicateForIncompleteReminders(
            withDueDateStarting: nil, ending: nil, calendars: nil)
        return await withCheckedContinuation { continuation in
            // Called on EventKit's own queue, so only plain values leave it.
            store.fetchReminders(matching: predicate) { @Sendable reminders in
                continuation.resume(
                    returning: (reminders ?? []).map { reminder in
                        let due = reminder.dueDateComponents
                        return AgendaReminder(
                            id: reminder.calendarItemIdentifier, title: reminder.title ?? "",
                            due: due.flatMap { ($0.calendar ?? .current).date(from: $0) }, hasTime: due?.hour != nil)
                    })
            }
        }
    }

    func add(_ reminder: AgendaReminder) throws(AgendaFailure) {
        guard let list = store.defaultCalendarForNewReminders() else {
            throw AgendaFailure(reason: String(localized: "Reminders has no list to add it to."))
        }
        let new = EKReminder(eventStore: store)
        new.title = reminder.title
        new.calendar = list
        if let due = reminder.due {
            let day: Set<Calendar.Component> = [.year, .month, .day]
            var gregorian = Calendar(identifier: .gregorian)
            gregorian.timeZone = .current
            var parts = gregorian.dateComponents(reminder.hasTime ? day.union([.hour, .minute]) : day, from: due)
            parts.calendar = gregorian
            new.dueDateComponents = parts
            // Without an alarm the Reminders app would stay silent at that time.
            if reminder.hasTime { new.addAlarm(EKAlarm(absoluteDate: due)) }
        }
        try save(new)
    }

    func complete(_ id: String) throws(AgendaFailure) {
        guard let reminder = store.calendarItem(withIdentifier: id) as? EKReminder else {
            throw AgendaFailure(reason: String(localized: "That reminder is gone."))
        }
        reminder.isCompleted = true
        try save(reminder)
    }

    private func save(_ reminder: EKReminder) throws(AgendaFailure) {
        do { try store.save(reminder, commit: true) } catch {
            throw AgendaFailure(reason: error.localizedDescription)
        }
    }
}
