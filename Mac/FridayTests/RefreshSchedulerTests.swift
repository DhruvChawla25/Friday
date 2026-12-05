// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Testing

@testable import Friday

@MainActor
final class SchedulerHarness {
    var clock = Date(timeIntervalSinceReferenceDate: 0)
    var runs: [RefreshScheduler.Reason] = []
    lazy var scheduler = RefreshScheduler(now: { [unowned self] in self.clock }) { [unowned self] in
        self.runs.append($0)
    }

    func advance(_ seconds: TimeInterval) { clock.addTimeInterval(seconds) }
}

@MainActor
struct RefreshSchedulerTests {
    @Test func runsOnFirstTickThenEveryTenMinutes() {
        let h = SchedulerHarness()
        h.scheduler.tick()
        h.advance(9 * 60)
        h.scheduler.tick()
        #expect(h.runs == [.timer])
        h.advance(60)
        h.scheduler.tick()
        #expect(h.runs == [.timer, .timer])
    }

    @Test func nothingRunsWhileAsleepAndWakeRunsImmediately() {
        let h = SchedulerHarness()
        h.scheduler.tick()
        h.scheduler.willSleep()
        h.advance(60 * 60)
        h.scheduler.tick()
        h.scheduler.badgeChanged()
        #expect(h.runs == [.timer])
        h.scheduler.didWake()
        #expect(h.runs == [.timer, .wake])
        // The wake check restarts the 10-minute clock.
        h.advance(5 * 60)
        h.scheduler.tick()
        #expect(h.runs == [.timer, .wake])
    }

    @Test func badgeChangesRunAtMostOncePerMinute() {
        let h = SchedulerHarness()
        h.scheduler.badgeChanged()
        h.advance(30)
        h.scheduler.badgeChanged()
        h.advance(30)
        h.scheduler.badgeChanged()
        #expect(h.runs == [.badgeChange, .badgeChange])
    }

    @Test func badgeCheckResetsTheTimer() {
        let h = SchedulerHarness()
        h.scheduler.tick()
        h.advance(8 * 60)
        h.scheduler.badgeChanged()
        h.advance(5 * 60)
        h.scheduler.tick()
        #expect(h.runs == [.timer, .badgeChange])
    }
}
