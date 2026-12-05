// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import AppKit
import Darwin

/// Keeps Friday from ever growing large enough for macOS's "Your system has
/// run out of application memory" warning. Every 30 s it reads Friday's own
/// memory footprint (the number Activity Monitor and Force Quit show). Past
/// the limit it restarts Friday quietly in the background: nothing Friday
/// keeps is lost (memory.txt and settings are already on disk).
///
/// If Friday hits the limit again within 10 minutes of a restart, something
/// is leaking fast, so it quits instead of looping.
@MainActor
final class MemoryGuard {
    enum Action: Equatable, Sendable { case none, warn, restart, quit }

    /// Logged once, as an early sign of a leak.
    nonisolated static let warnBytes: UInt64 = 750 << 20
    /// Friday normally uses about 100 MB.
    nonisolated static let limitBytes: UInt64 = 1536 << 20
    nonisolated static let loopWindow: TimeInterval = 10 * 60

    /// Environment variable a restarted copy gets: the old copy's pid, which
    /// it waits for instead of treating it as "another Friday is running".
    static let restartedFromKey = "FRIDAY_RESTARTED_FROM"
    private static let lastRestartKey = "MemoryGuard.lastRestart"

    /// FRIDAY_MEMORY_LIMIT_MB lowers the limit, to try the restart by hand.
    private let limit: UInt64 = {
        guard let text = ProcessInfo.processInfo.environment["FRIDAY_MEMORY_LIMIT_MB"], let mb = UInt64(text), mb > 0
        else { return limitBytes }
        return min(mb << 20, limitBytes)
    }()
    private var timer: Timer?
    private var warned = false
    private let defaults: UserDefaults

    init(defaults: UserDefaults = .standard) { self.defaults = defaults }

    /// Friday's footprint right now, in bytes (nil if macOS won't say).
    nonisolated static func footprint() -> UInt64? {
        var info = task_vm_info_data_t()
        var count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
        let result = withUnsafeMutablePointer(to: &info) { pointer in
            pointer.withMemoryRebound(to: integer_t.self, capacity: Int(count)) {
                task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count)
            }
        }
        return result == KERN_SUCCESS ? info.phys_footprint : nil
    }

    nonisolated static func decide(
        footprint: UInt64, warned: Bool, lastRestart: Date?, now: Date, limit: UInt64 = limitBytes
    ) -> Action {
        if footprint >= limit {
            if let lastRestart, now.timeIntervalSince(lastRestart) < loopWindow { return .quit }
            return .restart
        }
        return footprint >= min(warnBytes, limit / 2) && !warned ? .warn : .none
    }

    func start() {
        timer = Timer.scheduledTimer(withTimeInterval: 30, repeats: true) { _ in
            MainActor.assumeIsolated { self.check() }
        }
        timer?.tolerance = 5
    }

    func check() {
        guard let bytes = Self.footprint() else { return }
        let lastRestart = defaults.object(forKey: Self.lastRestartKey) as? Date
        switch Self.decide(footprint: bytes, warned: warned, lastRestart: lastRestart, now: Date(), limit: limit) {
        case .none:
            break
        case .warn:
            warned = true
            Log.app.notice("Memory guard: footprint \(bytes >> 20, privacy: .public) MB, above normal")
        case .restart:
            Log.app.error("Memory guard: footprint \(bytes >> 20, privacy: .public) MB, restarting Friday")
            defaults.set(Date(), forKey: Self.lastRestartKey)
            restart()
        case .quit:
            Log.app.fault(
                "Memory guard: footprint \(bytes >> 20, privacy: .public) MB again soon after a restart, quitting")
            exit(0)
        }
    }

    /// Opens a fresh copy in the background, then leaves at once. exit()
    /// rather than terminate: a leaking Friday may have stuck threads.
    private func restart() {
        let configuration = NSWorkspace.OpenConfiguration()
        configuration.activates = false
        configuration.addsToRecentItems = false
        configuration.createsNewApplicationInstance = true
        configuration.environment = [Self.restartedFromKey: String(ProcessInfo.processInfo.processIdentifier)]
        NSWorkspace.shared.openApplication(at: Bundle.main.bundleURL, configuration: configuration) { _, error in
            if let error { Log.app.error("Memory guard: relaunch failed: \(error.localizedDescription)") }
            exit(0)
        }
        // Backstop: leave even if the completion never comes.
        DispatchQueue.main.asyncAfter(deadline: .now() + 5) { exit(0) }
    }

    /// In a copy started by `restart()`: wait (up to 10 s) for the old copy to
    /// exit, so the one-Friday check doesn't hand over to it.
    static func waitForPreviousCopy() {
        guard let value = ProcessInfo.processInfo.environment[restartedFromKey], let pid = pid_t(value) else { return }
        let deadline = Date().addingTimeInterval(10)
        while kill(pid, 0) == 0, Date() < deadline { usleep(100_000) }
    }
}
