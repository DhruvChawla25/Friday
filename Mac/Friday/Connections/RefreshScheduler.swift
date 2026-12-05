// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import AppKit

/// Decides when Friday's heavier background checks run, so it stays up to
/// date without draining the battery:
/// - every 10 minutes (a loose timer that lets macOS batch wake-ups),
/// - immediately after the Mac wakes, never while it sleeps,
/// - when an unread badge changes (something new arrived), at most once a minute.
///
/// The cheap 5-second unread poll is separate; this only gates the heavy work.
@MainActor
final class RefreshScheduler {
    enum Reason: String, Equatable, Sendable {
        case launch, timer, wake, badgeChange
    }

    static let interval: TimeInterval = 10 * 60
    static let badgeGap: TimeInterval = 60

    private(set) var isAsleep = false
    private(set) var lastRun: Date?

    private let now: () -> Date
    private let work: (Reason) -> Void
    private var timer: Timer?
    private var observers: [NSObjectProtocol] = []

    init(now: @escaping () -> Date = { .now }, work: @escaping (Reason) -> Void) {
        self.now = now
        self.work = work
    }

    /// Runs once now, then keeps the schedule.
    func start() {
        run(.launch)
        // Check each minute whether 10 minutes have passed; the generous
        // tolerance lets macOS coalesce this with other wake-ups.
        timer = Timer.scheduledTimer(withTimeInterval: 60, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.tick() }
        }
        timer?.tolerance = 30
        let center = NSWorkspace.shared.notificationCenter
        observers = [
            center.addObserver(forName: NSWorkspace.willSleepNotification, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.willSleep() }
            },
            center.addObserver(forName: NSWorkspace.didWakeNotification, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.didWake() }
            },
        ]
    }

    func stop() {
        timer?.invalidate()
        timer = nil
        observers.forEach(NSWorkspace.shared.notificationCenter.removeObserver)
        observers = []
    }

    /// Timer tick: runs when 10 minutes have passed since the last check.
    func tick() {
        guard !isAsleep else { return }
        if let lastRun, now().timeIntervalSince(lastRun) < Self.interval { return }
        run(.timer)
    }

    func willSleep() {
        isAsleep = true
        Log.connections.info("Rechecks paused: Mac is going to sleep")
    }

    func didWake() {
        isAsleep = false
        run(.wake)
    }

    /// An unread badge changed: a notification arrived, so check now.
    func badgeChanged() {
        guard !isAsleep else { return }
        if let lastRun, now().timeIntervalSince(lastRun) < Self.badgeGap { return }
        run(.badgeChange)
    }

    private func run(_ reason: Reason) {
        lastRun = now()
        Log.connections.info("Recheck (\(reason.rawValue, privacy: .public))")
        work(reason)
    }
}
