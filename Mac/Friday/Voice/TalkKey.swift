// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import CoreGraphics
import Foundation

/// Recognises quick, clean taps of one key from regular readings of the keyboard.
/// Pure: the clock and the key state come in, so tests need no keyboard.
struct TapDetector {
    /// One reading.
    struct Reading: Equatable {
        var isDown: Bool
        /// Changes whenever any other key is pressed or another modifier is held.
        /// Option used to type "é" or as part of a shortcut is not a tap.
        var otherKeys: UInt32
        var time: TimeInterval
    }

    /// Held longer than this, it is not a tap.
    static let longestTap: TimeInterval = 0.35
    /// The second tap must start this soon after the first one ends.
    static let longestGap: TimeInterval = 0.4

    /// How many taps count as "yes": two to start talking, one to stop.
    var tapsNeeded = 2

    private var pressedAt: TimeInterval?
    private var otherKeysAtPress: UInt32 = 0
    private var taps = 0
    private var lastRelease: TimeInterval?

    /// True while a tap may be under way, when readings should come faster.
    var isCurious: Bool { pressedAt != nil || taps > 0 }

    /// Returns true on the reading that completes the last tap needed.
    mutating func feed(_ reading: Reading) -> Bool {
        if let lastRelease, pressedAt == nil,
            reading.time - lastRelease > Self.longestGap || reading.otherKeys != otherKeysAtPress
        {
            taps = 0
            self.lastRelease = nil
        }
        switch (pressedAt, reading.isDown) {
        case (nil, true):
            pressedAt = reading.time
            otherKeysAtPress = reading.otherKeys
        case (let start?, false):
            pressedAt = nil
            guard reading.time - start <= Self.longestTap, reading.otherKeys == otherKeysAtPress else {
                taps = 0
                lastRelease = nil
                return false
            }
            taps += 1
            lastRelease = reading.time
            if taps >= tapsNeeded {
                taps = 0
                lastRelease = nil
                return true
            }
        default: break
        }
        return false
    }
}

/// Watches the Right Option key everywhere, without the Accessibility or Input
/// Monitoring permission.
///
/// `RegisterEventHotKey` cannot watch a modifier on its own, and an `NSEvent`
/// global monitor needs Accessibility, which would let Friday see every key you
/// type. So Friday only asks macOS "is Right Option down?" a few times a second,
/// plus how many keys were pressed in total (a number, never which ones).
@MainActor
final class TalkKeyWatcher {
    static let enabledKey = "talkKey"

    /// Often enough to catch a quick tap, rare enough to cost next to nothing.
    private static let idleInterval: TimeInterval = 0.04
    private static let curiousInterval: TimeInterval = 0.015

    private var detector = TapDetector()
    private var timer: Timer?
    private let action: @MainActor () -> Void
    /// One tap is enough while this is true (a conversation is open).
    private let isTalking: @MainActor () -> Bool
    private let isEnabled: @MainActor () -> Bool

    init(
        isTalking: @escaping @MainActor () -> Bool,
        isEnabled: @escaping @MainActor () -> Bool = {
            UserDefaults.standard.object(forKey: TalkKeyWatcher.enabledKey) as? Bool ?? true
        },
        action: @escaping @MainActor () -> Void
    ) {
        self.isTalking = isTalking
        self.isEnabled = isEnabled
        self.action = action
    }

    func start() { schedule(after: Self.idleInterval) }

    private func schedule(after interval: TimeInterval) {
        let timer = Timer(timeInterval: interval, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated { self?.tick() }
        }
        timer.tolerance = interval / 4
        // .common, so it keeps working while a menu is open.
        RunLoop.main.add(timer, forMode: .common)
        self.timer = timer
    }

    private func tick() {
        // Switched off: only look at the setting, and rarely.
        guard isEnabled() || isTalking() else {
            detector = TapDetector()
            return schedule(after: 1)
        }
        detector.tapsNeeded = isTalking() ? 1 : 2
        if detector.feed(Self.read()) { action() }
        schedule(after: detector.isCurious ? Self.curiousInterval : Self.idleInterval)
    }

    private static func read() -> TapDetector.Reading {
        let state = CGEventSourceStateID.combinedSessionState
        let rightOption: CGKeyCode = 0x3D
        let others = CGEventSource.flagsState(state).intersection([.maskCommand, .maskControl, .maskShift])
        let presses = CGEventSource.counterForEventType(state, eventType: .keyDown)
        return .init(
            isDown: CGEventSource.keyState(state, key: rightOption),
            otherKeys: presses &+ UInt32(truncatingIfNeeded: others.rawValue),
            time: ProcessInfo.processInfo.systemUptime)
    }
}
