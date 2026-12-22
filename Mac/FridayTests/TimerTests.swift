// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Testing

@testable import Friday

/// Settings that never reach the disk.
final class ForgetfulDefaults: UserDefaults, @unchecked Sendable {
    private var values: [String: Any] = [:]

    init() { super.init(suiteName: nil)! }

    override func object(forKey key: String) -> Any? { values[key] }
    override func data(forKey key: String) -> Data? { values[key] as? Data }
    override func set(_ value: Any?, forKey key: String) { values[key] = value }
    override func removeObject(forKey key: String) { values[key] = nil }
}

struct SpokenDurationTests {
    @Test(arguments: [
        ("10 minutes", 600.0), ("90 seconds", 90), ("ninety seconds", 90), ("1 hour 15 minute", 4500),
        ("1 hour and 15 minutes", 4500), ("half an hour", 1800), ("a half hour", 1800), ("half hour", 1800),
        ("an hour and a half", 5400), ("one and a half hours", 5400), ("1.5 hours", 5400), ("1½ hours", 5400),
        ("2 1/2 minutes", 150), ("a minute and a half", 90), ("a quarter of an hour", 900),
        ("three quarters of an hour", 2700), ("a minute", 60), ("an hour", 3600), ("twenty-five minutes", 1500),
        ("a hundred and twenty seconds", 120), ("1h30m", 5400), ("1h 5m 10s", 3910), ("45s", 45), ("5mins", 300),
        ("10-minute", 600), ("1 hour 15", 4500), ("5 minutes 30", 330), ("a couple of minutes", 120),
        ("1,200 seconds", 1200), ("2 days", 172_800), ("0 minutes", 0), ("-5 minutes", -300),
    ])
    func readsLengthsOfTime(_ text: String, _ seconds: Double) {
        #expect(SpokenDuration.all(in: SpokenWords(text)).map(\.seconds) == [seconds])
    }

    @Test(arguments: [
        "10", "ten", "2 eggs", "5pm", "5:30", "the second round", "a second timer", "1e9 x", "nan minutes",
        "0x10 minutes", "a few minutes", "2nd", "",
    ])
    func ignoresWhatIsNoLengthOfTime(_ text: String) {
        #expect(SpokenDuration.all(in: SpokenWords(text)).isEmpty)
    }

    @Test func keepsSeparateLengthsApart() {
        let text = SpokenWords("5 minutes for eggs and 10 minutes for pasta")
        #expect(SpokenDuration.all(in: text).map(\.seconds) == [300, 600])
        #expect(SpokenDuration.all(in: SpokenWords("10 minutes 1 hour")).count == 2)
    }
}

struct TimerRequestTests {
    @Test(
        arguments: [
            ("set a timer for 10 minutes", 600.0, nil), ("Timer 90 seconds", 90, nil),
            ("timer for 5 minutes", 300, nil),
            ("1 hour 15 minute timer for pasta", 4500, "pasta"), ("start a 90 second timer", 90, nil),
            ("set a half hour timer", 1800, nil), ("set an hour and a half timer", 5400, nil),
            ("Hey Friday, could you set a timer for half an hour please?", 1800, nil),
            ("set a pasta timer for 10 minutes", 600, "pasta"), ("set a 10 minute pasta timer", 600, "pasta"),
            ("set a timer for the Pasta for 10 minutes", 600, "Pasta"),
            ("timer for 2 eggs for 6 minutes", 360, "2 eggs"),
            ("set a 20 minute timer called laundry", 1200, "laundry"), ("set a timer for 10", 600, nil),
            ("set a second timer for 5 minutes", 300, nil), ("timer 10 minutes tea", 600, "tea"),
            ("set a timer for 10 minutes to check the oven", 600, "check the oven"),
            ("set a timer for 10 minutes from now", 600, nil), ("set a timer for me for 3 minutes", 180, nil),
            ("create a countdown of 30 seconds", 30, nil), ("set a timer for -5 minutes", -300, nil),
        ] as [(String, Double, String?)])
    func setsWithoutTheModel(_ text: String, _ seconds: Double, _ label: String?) {
        #expect(TimerRequest(Command(text)) == .set(seconds: seconds, label: label))
    }

    @Test func asksHowLongWhenItIsNotSaid() {
        #expect(TimerRequest(Command("set a timer")) == .set(seconds: nil, label: nil))
        #expect(TimerRequest(Command("set a timer for pasta")) == .set(seconds: nil, label: "pasta"))
        #expect(TimerRequest(Command("set a timer for 5:30")) == .set(seconds: nil, label: nil))
    }

    @Test(
        arguments: [
            ("how long is left", .list(.any)), ("how much time is left?", .list(.any)),
            ("how long is left on the pasta timer", .list(.label("pasta"))), ("what timers are running", .list(.any)),
            ("list my timers", .list(.any)), ("when does the timer end", .list(.any)),
            ("how long until the tea timer goes off", .list(.label("tea"))), ("show all timers", .list(.any)),
            ("what timers do I have set", .list(.any)), ("cancel the pasta timer", .cancel(.label("pasta"))),
            ("cancel the timer for pasta", .cancel(.label("pasta"))), ("cancel all timers", .cancel(.all)),
            ("cancel all of my timers", .cancel(.all)), ("stop the timer", .cancel(.any)),
            ("cancel my timers", .cancel(.all)), ("turn off the 10 minute timer", .cancel(.duration(600))),
            ("cancel the half an hour timer", .cancel(.duration(1800))),
            ("cancel the 10 minute pasta timer", .cancel(.label("pasta"))),
        ] as [(String, TimerRequest)])
    func listsAndCancelsWithoutTheModel(_ text: String, _ request: TimerRequest) {
        #expect(TimerRequest(Command(text)) == request)
    }

    @Test(arguments: [
        "what time is it", "open Timer", "remember to set a timer for 5 minutes", "how do I set a timer for 5 minutes",
        "what is a timer", "timer", "don't set a timer", "cancel my 5 pm meeting", "remind me in 10 minutes to call",
        "add 5 minutes to the pasta timer", "set a timer for 5 minutes and another for 10 minutes",
        "cancel all timers except pasta", "set a 10 minute timer and open Safari", "show me how to set a timer",
        "how long should the timer be", "stop the music", "how long is the movie", "pause the timer",
        "pause the 10 minute timer", "",
    ])
    func leavesTheRestToOthers(_ text: String) {
        #expect(TimerRequest(Command(text)) == nil)
    }

    @Test func theUsersWordsBeatTheModelsNumber() {
        let wrong = TimerRequest.set(seconds: 90 * 60, label: nil)
        #expect(wrong.corrected(by: "count 90 seconds down for me") == .set(seconds: 90, label: nil))
        #expect(wrong.corrected(by: "give me a while on the clock") == wrong)
        // Two lengths: only one the user said.
        let two = "5 minutes for eggs, then 10 minutes for tea"
        #expect(TimerRequest.set(seconds: 300, label: "eggs").corrected(by: two) == .set(seconds: 300, label: "eggs"))
        #expect(wrong.corrected(by: two) == .set(seconds: nil, label: nil))
    }

    @Test func theUsersWordsNameTheTimerTheModelForgot() {
        let cancel = TimerRequest.cancel(.any)
        #expect(cancel.corrected(by: "scrap the laundry timer") == .cancel(.label("laundry")))
        #expect(cancel.corrected(by: "kill that countdown") == .cancel(.any))
        #expect(cancel.corrected(by: "I no longer want any of these, bin all timers") == .cancel(.all))
        #expect(cancel.corrected(by: "drop all timers but the pasta one") == .cancel(.unclear))
        #expect(TimerRequest.cancel(.label("tea")).corrected(by: "the tea is ready") == .cancel(.label("tea")))
    }
}

@MainActor
struct TimerSkillTests {
    let clock = TestClock()
    let defaults = ForgetfulDefaults()
    let store: TimerStore
    let skill: TimerSkill

    init() throws {
        clock.advance(hours: 6)  // 14:00 UTC
        store = Self.makeStore(defaults, clock)
        skill = TimerSkill(
            store: store, locale: Locale(identifier: "en_GB"), timeZone: try #require(TimeZone(identifier: "UTC")))
    }

    /// Never wakes by itself: tests move the clock and ask.
    private static func makeStore(_ defaults: UserDefaults, _ clock: TestClock) -> TimerStore {
        TimerStore(defaults: defaults, now: { clock.date }, sleep: { _ in try await Task.sleep(for: .seconds(3600)) })
    }

    private func say(_ text: String) async -> String { await skill.handle(Command(text)) }

    @Test func setsListsAndCancels() async {
        #expect(await say("set a timer for 10 minutes") == "Timer set for 10 minutes. It ends at 14:10.")
        #expect(
            await say("1 hour 15 minute timer for pasta")
                == "Timer set for 1 hour, 15 minutes: pasta. It ends at 15:15.")
        clock.date += 30.4
        #expect(
            await say("how long is left") == """
                9 minutes, 30 seconds left on the timer for 10 minutes.
                1 hour, 14 minutes, 30 seconds left on the pasta timer.
                """)
        #expect(await say("how long is left on the tea timer").hasPrefix("No running timer matches \"tea\".\n"))
        #expect(await say("cancel the timer").hasPrefix("Which one? Running: the timer for 10 minutes and the pasta"))
        #expect(await say("cancel the tea timer") == "No running timer matches \"tea\".")
        #expect(store.timers.count == 2)
        #expect(await say("cancel the pasta timer") == "Cancelled the pasta timer.")
        #expect(await say("stop the timer") == "Cancelled the timer for 10 minutes.")
        #expect(await say("how long is left") == "No timers are running.")
        #expect(await say("cancel all timers") == "No timers are running.")
    }

    @Test func cancelsAllAtOnce() async {
        _ = await say("timer 5 minutes")
        _ = await say("timer 6 minutes")
        #expect(await say("cancel all timers") == "Cancelled all 2 timers.")
        #expect(store.timers.isEmpty)
    }

    @Test func refusesSillyLengths() async {
        for text in ["set a timer for 0 minutes", "set a timer for -5 minutes", "set a timer for 0.4 seconds"] {
            #expect(await say(text) == "A timer needs at least one second.")
        }
        #expect(await say("set a timer for 2 days") == "A timer can run for 24 hours at most.")
        let huge = "set a timer for \(String(repeating: "9", count: 400)) hours"
        #expect(await say(huge) == "A timer can run for 24 hours at most.")
        #expect(await say("set a timer") == TimerSkill.howLong)
        #expect(store.timers.isEmpty)
        for _ in 0..<TimerStore.maxCount { _ = await say("timer 5 minutes") }
        #expect(await say("timer 5 minutes") == "20 timers are already running. Cancel one first.")
    }

    @Test func sameNameGetsANumber() async {
        for _ in 0..<3 { _ = await say("5 minute timer for pasta") }
        #expect(store.timers.compactMap(\.label).sorted() == ["pasta", "pasta 2", "pasta 3"])
        #expect(await say("cancel the pasta timer") == "Cancelled the pasta timer.")
        #expect(store.timers.count == 2)
    }

    @Test func endsByDateHoweverLongTheMacSlept() async throws {
        var ended: [[RunningTimer]] = []
        store.onEnd = { ended.append($0) }
        try store.set(seconds: 60, label: "tea")
        try store.set(seconds: 120, label: "eggs")
        try store.set(seconds: 7200, label: "bread")
        clock.date += 59
        store.endDueTimers()
        #expect(ended.isEmpty)
        clock.advance(hours: 1)
        store.endDueTimers()
        store.endDueTimers()
        #expect(ended.map { $0.map(\.label) } == [["tea", "eggs"]])
        #expect(store.timers.map(\.label) == ["bread"])
    }

    @Test func wakesUpForTheNextTimer() async throws {
        let store = TimerStore(defaults: defaults)
        await withCheckedContinuation { continuation in
            store.onEnd = { _ in continuation.resume() }
            _ = try? store.set(seconds: 1, label: nil)
        }
        #expect(store.timers.isEmpty)
    }

    @Test func survivesARestart() throws {
        try store.set(seconds: 60, label: "tea")
        try store.set(seconds: 7200, label: "bread")
        clock.date += 600
        let restarted = Self.makeStore(defaults, clock)
        var ended: [String?] = []
        restarted.onEnd = { ended += $0.map(\.label) }
        restarted.restore()
        #expect(ended == ["tea"])
        #expect(restarted.timers.map(\.label) == ["bread"])
        #expect(restarted.timers.map(restarted.remaining) == [6600])

        // Days later nobody waits for it, and nothing stays behind in the settings.
        clock.advance(hours: 72)
        let late = Self.makeStore(defaults, clock)
        late.onEnd = { _ in Issue.record("too old to announce") }
        late.restore()
        #expect(late.timers.isEmpty)
        #expect(defaults.data(forKey: TimerStore.defaultsKey) == nil)
    }

    @Test func bellSaysWhichTimerAndWhenIfLate() async throws {
        var sounds = 0
        var lines: [String] = []
        let clock = clock
        let bell = TimerBell(
            now: { clock.date }, locale: skill.locale, timeZone: skill.timeZone, playSound: { sounds += 1 },
            pause: {}, announce: { lines.append($0) })
        let tea = try store.set(seconds: 60, label: "tea")
        let plain = try store.set(seconds: 600, label: nil)
        clock.date += 600
        await bell.ring([tea, plain])
        #expect(sounds == 1)
        #expect(lines == ["The tea timer ended at 14:01. The timer for 10 minutes is done."])
    }

    @Test func modelsTimersGoThroughTheSkill() async {
        let registry = SkillRegistry(skills: [skill])
        #expect(registry.skill(for: Command("give me ninety seconds on the clock")) == nil)
        let request = TimerRequest.set(seconds: 5400, label: nil).corrected(by: "give me ninety seconds on the clock")
        #expect(skill.run(request) == "Timer set for 1 minute, 30 seconds. It ends at 14:01.")
        #expect(skill.run(.cancel(.unclear)).hasPrefix("Which one?"))
        #expect(store.timers.count == 1)
    }
}
