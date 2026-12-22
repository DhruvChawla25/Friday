// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Testing

@testable import Friday

/// Wednesday, 23 December 2026, 10:00 in London (UTC in winter), weeks from Monday.
enum AgendaClock {
    static let now = date("2026-12-23T10:00")
    static var calendar: Calendar {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "Europe/London")!
        calendar.locale = Locale(identifier: "en_US")
        calendar.firstWeekday = 2
        return calendar
    }

    static func date(_ text: String) -> Date {
        let style = Date.ISO8601FormatStyle(timeZone: TimeZone(identifier: "Europe/London")!)
            .year().month().day().time(includingFractionalSeconds: false)
        return try! Date(text + ":00", strategy: style)
    }
}

struct WhenParserTests {
    private func read(_ text: String, length: Bool = true) -> WhenParser.Reading {
        WhenParser(now: AgendaClock.now, calendar: AgendaClock.calendar).read(text, takesLength: length)
    }

    @Test(arguments: [
        ("dentist on Friday at 4pm", "2026-12-25T16:00"), ("dentist tomorrow at 4:30 p.m.", "2026-12-24T16:30"),
        ("dentist at 6 PM", "2026-12-23T18:00"), ("dentist in 2 hours", "2026-12-23T12:00"),
        ("dentist in an hour and a half", "2026-12-23T11:30"), ("dentist in 45 minutes", "2026-12-23T10:45"),
        ("dentist at 8 tonight", "2026-12-23T20:00"), ("dentist tomorrow at 7 in the morning", "2026-12-24T07:00"),
        ("dentist tomorrow evening at 7", "2026-12-24T19:00"), ("dentist tomorrow at noon", "2026-12-24T12:00"),
        ("dentist on 25 December at 16:00", "2026-12-25T16:00"), ("dentist Jan 5th at 9am", "2027-01-05T09:00"),
        ("dentist on Friday, 25 December at 9am", "2026-12-25T09:00"), ("dentist 2026-12-30T09:15", "2026-12-30T09:15"),
        ("dentist 2026-12-30T09:15:00+05:30", "2026-12-30T03:45"), ("dentist on 28/12 at 12am", "2026-12-28T00:00"),
        ("dentist tomorrow at half past 4 pm", "2026-12-24T16:30"), ("dentist in 3 days at 4pm", "2026-12-26T16:00"),
        ("dentist tomorrow at quarter to 5 pm", "2026-12-24T16:45"), ("dentist on the 28th at 9am", "2026-12-28T09:00"),
        ("dentist this afternoon at 3", "2026-12-23T15:00"),
        ("dentist the day after tomorrow at 1pm", "2026-12-25T13:00"),
    ])
    func clearTimes(_ text: String, _ expected: String) {
        let reading = read(text)
        #expect(reading.moment == .success(.init(date: AgendaClock.date(expected), hasTime: true)), "\(text)")
        #expect(reading.rest == "dentist", "\(text)")
    }

    @Test func daysWithoutATime() {
        let friday = WhenParser.Moment(date: AgendaClock.date("2026-12-25T00:00"), hasTime: false)
        #expect(read("report by Friday").moment == .success(friday))
        #expect(read("report in 2 days").moment == .success(friday))
        #expect(read("report").moment == nil)
    }

    @Test func unclearTimesAreQuestions() {
        func doubt(_ text: String) -> WhenParser.Doubt? {
            if case .failure(let doubt)? = read(text).moment { return doubt }
            return nil
        }
        let date = AgendaClock.date
        #expect(doubt("x tomorrow at 4") == .morningOrAfternoon(hour: 4, minute: 0))
        #expect(doubt("x on Thursday at one") == .morningOrAfternoon(hour: 1, minute: 0))
        #expect(doubt("x tomorrow 4:30") == .morningOrAfternoon(hour: 4, minute: 30))
        #expect(doubt("x tomorrow morning") == .noTime(day: date("2026-12-24T00:00")))
        #expect(doubt("x next Friday at 4pm") == .whichDay([date("2026-12-25T00:00"), date("2027-01-01T00:00")]))
        #expect(doubt("x on Wednesday at 4pm") == .whichDay([date("2026-12-23T00:00"), date("2026-12-30T00:00")]))
        #expect(doubt("x on 5/1 at 4pm") == .whichDay([date("2027-01-05T00:00"), date("2027-05-01T00:00")]))
        #expect(doubt("x at 9am") == .passedToday(date("2026-12-23T09:00")))
        #expect(doubt("x yesterday at 9am") == .passed(.init(date: date("2026-12-22T09:00"), hasTime: true)))
        #expect(doubt("x every Monday at 9am") == .repeats)
        #expect(doubt("x on Friday or Saturday at 9am") == .conflict)
        #expect(doubt("x on Thursday 25 December at 9am") == .conflict)
        #expect(doubt("x at 4pm or 5pm") == .conflict)
        #expect(doubt("x at 8am tonight") == .conflict)
        for text in [
            "x on 30 February at 9am", "x next week", "x by Christmas", "x tomorrow at midnight", "x before 6pm",
            "x tomorrow at 25:00", "x at 16pm", "x in a few hours", "x on 28 March 2027 at 1:30 am",
        ] {
            #expect(doubt(text) == .unknown, "\(text)")
        }
    }

    @Test func lengths() {
        #expect(read("x tomorrow at 4pm for 30 minutes").minutes == 30)
        #expect(read("x tomorrow at 4pm for an hour and a half").minutes == 90)
        #expect(read("x tomorrow at 4pm for 1 hour 15 minutes").minutes == 75)
        #expect(read("x tomorrow at 4pm").minutes == nil)
        let span = read("x tomorrow from 4 to 5:30pm")
        #expect(span.minutes == 90)
        #expect(span.moment == .success(.init(date: AgendaClock.date("2026-12-24T16:00"), hasTime: true)))
        #expect(WhenParser.mentionedMinutes(in: "a two hour lab session") == 120)
        // For a reminder it is part of what to do.
        #expect(read("run for 30 minutes at 6pm", length: false).rest == "run for 30 minutes")
    }

    @Test func titlesKeepTheirWords() {
        #expect(read("prepare tomorrow's talk at 6pm").rest == "prepare tomorrow's talk")
        #expect(read("meet at 10 Downing Street tomorrow at 4pm").rest == "meet at 10 Downing Street")
        let quoted = read("“Friday Night Lights” tomorrow at 8pm")
        #expect(quoted.rest == "Friday Night Lights")
        #expect(quoted.moment == .success(.init(date: AgendaClock.date("2026-12-24T20:00"), hasTime: true)))
    }
}
