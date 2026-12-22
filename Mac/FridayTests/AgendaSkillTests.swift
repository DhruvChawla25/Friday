// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import EventKit
import Testing

@testable import Friday

/// Events and reminders in memory. The real ones are never touched.
@MainActor
final class FakeAgenda: AgendaStoring {
    var granted: CalendarSource.Access = .granted
    var allows = true
    var asked: [EKEntityType] = []
    var places = [
        AgendaCalendar(id: "home", name: "Home", account: "iCloud", provider: .apple, isDefault: true)
    ]
    var stored: [AgendaEvent] = []
    var reminders: [AgendaReminder] = []
    var added: [AgendaReminder] = []
    var completed: [String] = []

    nonisolated init() {}

    func access(to kind: EKEntityType) -> CalendarSource.Access { granted }
    func requestAccess(to kind: EKEntityType) async -> Bool {
        asked.append(kind)
        return allows
    }
    func calendars() -> [AgendaCalendar] { places }
    func events(in interval: DateInterval) -> [AgendaEvent] { stored }
    func add(_ event: AgendaEvent) throws(AgendaFailure) { stored.append(event) }
    func openReminders() async -> [AgendaReminder] { reminders }
    func add(_ reminder: AgendaReminder) throws(AgendaFailure) { added.append(reminder) }
    func complete(_ id: String) throws(AgendaFailure) { completed.append(id) }
}

@MainActor
struct AgendaSkillTests {
    private let store = FakeAgenda()
    private var skill: AgendaSkill {
        AgendaSkill(store: store, now: { AgendaClock.now }, calendar: AgendaClock.calendar)
    }
    private let date = AgendaClock.date

    private func say(_ text: String) async -> String {
        guard skill.canHandle(Command(text)) else { return "not handled" }
        return await skill.handle(Command(text)).replacing("\u{202F}", with: " ")
    }

    @Test func addsAnEventAndSaysWhen() async {
        let reply = await say("add dentist on Friday at 4pm for 30 minutes")
        #expect(
            store.stored == [
                AgendaEvent(
                    title: "dentist", start: date("2026-12-25T16:00"), end: date("2026-12-25T16:30"), calendarID: "home"
                )
            ])
        for part in ["dentist", "Friday", "25", "2026", "4:00 PM", "30 minutes", "Home"] {
            #expect(reply.contains(part), "\(reply)")
        }
    }

    @Test func unclearRequestsWriteNothingAndNeverPrompt() async {
        store.granted = .needsPrompt
        #expect(await say("add dentist on Friday at 4").contains("AM or"))
        #expect(await say("add lunch to my calendar").contains("When is"))
        #expect(await say("add lunch to my calendar tomorrow").contains("What time"))
        #expect(await say("add an event tomorrow at 4pm").contains("called"))
        #expect(await say("remind me").contains("What should I remind you of"))
        #expect(await say("remind me to stretch every day at 8pm").contains("not repeating"))
        #expect(store.stored.isEmpty && store.added.isEmpty && store.asked.isEmpty)
    }

    @Test func listsADay() async {
        store.stored = [
            AgendaEvent(
                title: "Lab", start: date("2026-12-24T14:00"), end: date("2026-12-24T15:00"), calendarID: "home"),
            AgendaEvent(
                title: "Old", start: date("2026-12-23T14:00"), end: date("2026-12-24T00:00"), calendarID: "home"),
        ]
        let reply = await say("what's on my calendar tomorrow?")
        #expect(reply.contains("2:00 PM–3:00 PM: Lab"), "\(reply)")
        #expect(!reply.contains("Old"))
        #expect(await say("what's on my calendar next week").hasPrefix("Nothing on"))
        #expect(await say("what's on my Google calendar today").contains("No Google calendar is set up"))
        #expect(await say("add lunch to my outlook calendar tomorrow at 1pm").contains("No Outlook calendar"))
        #expect(store.stored.count == 2)
    }

    @Test func aNamedAccountShowsOnlyItsOwn() async {
        store.places.append(AgendaCalendar(id: "g", name: "Work", account: "Google", provider: .google))
        store.stored = ["home", "g"].map {
            AgendaEvent(
                title: "in \($0)", start: date("2026-12-23T14:00"), end: date("2026-12-23T15:00"), calendarID: $0)
        }
        let reply = await skill.perform(.events(range: "today", calendar: "google"), said: "my google stuff")
        #expect(reply.contains("in g") && !reply.contains("in home"))
        _ = await say("add lunch to my google calendar tomorrow at 1pm")
        #expect(store.stored.last?.calendarID == "g")
    }

    @Test func addsReminders() async {
        let reply = await say("remind me to call the bank at 6pm")
        #expect(
            store.added.last
                == AgendaReminder(id: "", title: "call the bank", due: date("2026-12-23T18:00"), hasTime: true))
        #expect(reply.contains("6:00 PM") && reply.contains("23"), "\(reply)")
        _ = await say("Remind me tomorrow to pay the fees")
        #expect(store.added.last == AgendaReminder(id: "", title: "pay the fees", due: date("2026-12-24T00:00")))
        #expect(await say("remind me to buy milk").contains("no date"))
        #expect(store.added.last == AgendaReminder(id: "", title: "buy milk"))
    }

    @Test func listsReminders() async {
        store.reminders = [
            AgendaReminder(id: "1", title: "Someday"),
            AgendaReminder(id: "2", title: "Overdue", due: date("2026-12-20T00:00")),
            AgendaReminder(id: "3", title: "Later", due: date("2026-12-28T00:00")),
        ]
        let all = await say("what are my reminders")
        #expect(["Someday", "Overdue", "Later"].allSatisfy(all.contains))
        let today = await say("what are my reminders today")
        #expect(today.contains("Overdue") && !today.contains("Later") && !today.contains("Someday"))
    }

    @Test func marksOneDoneAndAsksWhenThereAreMore() async {
        store.reminders = [
            AgendaReminder(id: "1", title: "Call the bank"),
            AgendaReminder(id: "2", title: "Call the bank about the loan"),
            AgendaReminder(id: "3", title: "Gym", due: date("2026-12-25T00:00")),
            AgendaReminder(id: "4", title: "Gym", due: date("2026-12-26T00:00")),
        ]
        #expect(await say("mark call the bank as done") == "Marked \"Call the bank\" as done.")
        #expect(await say("mark bank as done").contains("Which one?"))
        #expect(await say("mark gym as done").contains("Which one?"))
        #expect(await say("mark dentist as done").hasPrefix("No open reminder"))
        #expect(await say("mark everything as done").hasPrefix("Which reminder"))
        #expect(store.completed == ["1"])
        #expect(await say("mark gym on Friday as done") == "Marked \"Gym\" as done.")
        #expect(store.completed == ["1", "3"])
    }

    @Test func accessIsAskedOnceAndRefusalSaysWhere() async {
        store.granted = .needsPrompt
        store.allows = false
        #expect(await say("what are my reminders").contains("Privacy & Security → Reminders"))
        #expect(store.asked == [.reminder])
        store.granted = .denied
        #expect(await say("what's on my calendar").contains("Privacy & Security → Calendars"))
        #expect(await say("remind me to buy milk").contains("Reminders"))
        #expect(store.asked == [.reminder] && store.added.isEmpty)
    }

    @Test func theModelCannotMakeUpTitlesOrTimes() async {
        let said = "put a two hour lab session down for tomorrow at 2pm"
        _ = await skill.perform(.addEvent(title: "Lab session", minutes: 5), said: said)
        #expect(store.stored.last?.end == date("2026-12-24T16:00"))
        _ = await skill.perform(.addEvent(title: "Party", minutes: nil), said: said)
        _ = await skill.perform(.addEvent(title: "lab", minutes: nil), said: "I have a lab")
        #expect(store.stored.count == 1)
        _ = await skill.perform(.addReminder(title: "fees", due: "2026-12-31"), said: "fees when the month is over")
        #expect(store.added.isEmpty)
    }

    @Test(arguments: [
        "add dark mode to my site by Friday", "add a note to call mum at 5pm", "remind me what I said",
        "open Calendar", "open reminders", "what time is it", "what day is it today", "remember my locker is 12",
        "book a flight to Delhi tomorrow", "what's playing", "check whatsapp", "add milk to my shopping list at 5pm",
        "what should I do today",
    ])
    func leavesOtherCommandsAlone(_ text: String) {
        #expect(!skill.canHandle(Command(text)))
    }

    @Test func accountsAreRecognised() {
        #expect(CalendarProvider.of(account: "iCloud", type: .calDAV, calendar: "Home") == .apple)
        #expect(CalendarProvider.of(account: "Google", type: .calDAV, calendar: "Work") == .google)
        #expect(CalendarProvider.of(account: "Uni", type: .calDAV, calendar: "me@gmail.com") == .google)
        #expect(CalendarProvider.of(account: "Work", type: .exchange, calendar: "Calendar") == .outlook)
        #expect(CalendarProvider.of(account: "Uni", type: .calDAV, calendar: "Classes") == nil)
    }
}
