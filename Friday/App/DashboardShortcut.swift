// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Observation

/// Something that holds a registered system-wide shortcut.
@MainActor
protocol HotKeyRegistration: AnyObject {
    var isRegistered: Bool { get }
    func unregister()
}

extension GlobalHotKey: HotKeyRegistration {}

/// The shortcut that toggles the dashboard. Changing it re-registers the
/// hot key straight away and saves it, so it survives restarts.
@MainActor
@Observable
final class DashboardShortcut {
    typealias Register = @MainActor (HotKeyShortcut, @escaping @MainActor () -> Void) -> any HotKeyRegistration

    enum ChangeResult: Equatable {
        case changed
        /// Needs ⌃, ⌥ or ⌘ and a real key.
        case unusable
        /// Another app owns it; the previous shortcut stays.
        case taken
    }

    private(set) var current: HotKeyShortcut
    /// False when `current` could not be registered (another app owns it).
    private(set) var isRegistered = false

    @ObservationIgnored private var hotKey: (any HotKeyRegistration)?
    @ObservationIgnored private var action: @MainActor () -> Void = {}
    @ObservationIgnored private let defaults: UserDefaults
    @ObservationIgnored private let register: Register

    init(
        defaults: UserDefaults = .standard,
        register: @escaping Register = { shortcut, action in
            GlobalHotKey(keyCode: shortcut.keyCode, modifiers: shortcut.modifiers, action: action)
        }
    ) {
        self.defaults = defaults
        self.register = register
        current = HotKeyShortcut.load(from: defaults)
    }

    /// Registers the saved shortcut. Call once at launch.
    func start(action: @escaping @MainActor () -> Void) {
        self.action = action
        isRegistered = activate(current)
    }

    @discardableResult
    func change(to shortcut: HotKeyShortcut) -> ChangeResult {
        guard shortcut.isUsable else { return .unusable }
        let previous = current
        if activate(shortcut) {
            current = shortcut
            isRegistered = true
            shortcut.save(to: defaults)
            return .changed
        }
        // Keep the shortcut that worked before.
        isRegistered = activate(previous)
        return .taken
    }

    @discardableResult
    func reset() -> ChangeResult { change(to: .standard) }

    /// Lets the Settings recorder see the key press instead of the hot key firing.
    func pause() {
        hotKey?.unregister()
        hotKey = nil
    }

    func resume() {
        guard hotKey == nil else { return }
        isRegistered = activate(current)
    }

    private func activate(_ shortcut: HotKeyShortcut) -> Bool {
        hotKey?.unregister()
        hotKey = nil
        let candidate = register(shortcut, action)
        guard candidate.isRegistered else {
            candidate.unregister()
            return false
        }
        hotKey = candidate
        return true
    }
}
