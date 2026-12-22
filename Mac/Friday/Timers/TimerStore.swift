// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// A timer that is running. It ends at a date, so sleep or a busy Mac cannot make it drift.
struct RunningTimer: Codable, Equatable, Identifiable, Sendable {
    let id: UUID
    let label: String?
    /// How long it was set for, in seconds.
    let duration: TimeInterval
    let end: Date
}

/// Holds the running timers and says when one is over.
///
/// They are saved in Friday's settings until they end, because Friday may
/// restart by itself (see MemoryGuard) and a timer must not vanish with it.
@MainActor
final class TimerStore {
    enum Problem: Error, Equatable { case tooShort, tooLong, tooMany }

    nonisolated static let maxDuration: TimeInterval = 24 * 60 * 60
    nonisolated static let maxCount = 20
    static let defaultsKey = "runningTimers"

    /// Soonest first.
    private(set) var timers: [RunningTimer] = []
    /// Called once with the timers that just ended: several at a time after sleep.
    var onEnd: (([RunningTimer]) -> Void)?

    private let defaults: UserDefaults
    private let now: @MainActor () -> Date
    private let sleep: @Sendable (TimeInterval) async throws -> Void
    private var waiting: Task<Void, Never>?
    /// Held while a timer runs, so App Nap does not delay it. The Mac may still sleep.
    private var activity: (any NSObjectProtocol)?

    init(
        defaults: UserDefaults = .standard, now: @escaping @MainActor () -> Date = { .now },
        // The continuous clock keeps counting while the Mac sleeps.
        sleep: @escaping @Sendable (TimeInterval) async throws -> Void = {
            try await Task.sleep(for: .seconds($0), tolerance: .zero, clock: .continuous)
        }
    ) {
        self.defaults = defaults
        self.now = now
        self.sleep = sleep
    }

    /// Picks up the timers from before a restart. Those that ended meanwhile end now;
    /// after a day nobody is waiting for them any more.
    func restore() {
        guard let data = defaults.data(forKey: Self.defaultsKey),
            let saved = try? JSONDecoder().decode([RunningTimer].self, from: data)
        else { return }
        let oldest = now().addingTimeInterval(-Self.maxDuration)
        let known = Set(timers.map(\.id))
        timers += saved.filter { $0.end > oldest && !known.contains($0.id) }
        changed()
        endDueTimers()
    }

    @discardableResult
    func set(seconds: TimeInterval, label: String?) throws(Problem) -> RunningTimer {
        let seconds = seconds.rounded()
        guard seconds >= 1 else { throw .tooShort }
        guard seconds <= Self.maxDuration else { throw .tooLong }
        guard timers.count < Self.maxCount else { throw .tooMany }
        let timer = RunningTimer(
            id: UUID(), label: label.map(freeLabel), duration: seconds, end: now().addingTimeInterval(seconds))
        timers.append(timer)
        changed()
        return timer
    }

    func cancel(_ cancelled: [RunningTimer]) {
        let ids = Set(cancelled.map(\.id))
        timers.removeAll { ids.contains($0.id) }
        changed()
    }

    func remaining(_ timer: RunningTimer) -> TimeInterval { max(0, timer.end.timeIntervalSince(now())) }

    /// Ends every timer whose date has passed, and waits for the next one.
    func endDueTimers() {
        let date = now()
        let due = timers.filter { $0.end <= date }
        if !due.isEmpty {
            timers.removeAll { $0.end <= date }
            changed()
            onEnd?(due)
        }
    }

    /// "pasta", then "pasta 2", so each can be named.
    private func freeLabel(_ label: String) -> String {
        let taken = Set(timers.compactMap { $0.label?.lowercased() })
        guard taken.contains(label.lowercased()) else { return label }
        let number = (2...Self.maxCount + 1).first { !taken.contains("\(label) \($0)".lowercased()) }
        return "\(label) \(number ?? 2)"
    }

    private func changed() {
        timers.sort { $0.end < $1.end }
        if timers.isEmpty {
            defaults.removeObject(forKey: Self.defaultsKey)
        } else if let data = try? JSONEncoder().encode(timers) {
            defaults.set(data, forKey: Self.defaultsKey)
        }
        keepAwakeFromNap(!timers.isEmpty)
        waitForNext()
    }

    private func waitForNext() {
        waiting?.cancel()
        guard let next = timers.first else { return waiting = nil }
        let wait = remaining(next)
        waiting = Task { [weak self, sleep] in
            try? await sleep(wait)
            guard !Task.isCancelled, let self else { return }
            // Early by a hair, or the Mac's clock was set back: wait for the rest.
            if self.remaining(next) > 0 { self.waitForNext() } else { self.endDueTimers() }
        }
    }

    private func keepAwakeFromNap(_ isRunning: Bool) {
        if isRunning, activity == nil {
            activity = ProcessInfo.processInfo.beginActivity(
                options: .userInitiatedAllowingIdleSystemSleep, reason: "A timer is running")
        } else if !isRunning, let activity {
            ProcessInfo.processInfo.endActivity(activity)
            self.activity = nil
        }
    }
}
