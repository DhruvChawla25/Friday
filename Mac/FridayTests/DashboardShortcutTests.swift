// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import AppKit
import Carbon.HIToolbox
import Foundation
import Testing

@testable import Friday

@MainActor
private final class FakeHotKey: HotKeyRegistration {
    let isRegistered: Bool
    private(set) var released = false
    init(isRegistered: Bool) { self.isRegistered = isRegistered }
    func unregister() { released = true }
}

@MainActor
private final class FakeSystem {
    /// Shortcuts another app already owns.
    var taken: Set<String> = []
    private(set) var live: [FakeHotKey] = []

    var register: DashboardShortcut.Register {
        { [self] shortcut, _ in
            let key = FakeHotKey(isRegistered: !taken.contains(shortcut.displayString))
            live.append(key)
            return key
        }
    }

    /// How many shortcuts are registered right now (should never be more than one).
    var activeCount: Int { live.filter { $0.isRegistered && !$0.released }.count }
}

private func freshDefaults() -> UserDefaults {
    let name = "DashboardShortcutTests-\(UUID().uuidString)"
    let defaults = UserDefaults(suiteName: name)!
    defaults.removePersistentDomain(forName: name)
    return defaults
}

private let cmdK = HotKeyShortcut(keyCode: UInt32(kVK_ANSI_K), modifiers: UInt32(cmdKey | shiftKey), keyName: "K")

struct HotKeyShortcutTests {
    @Test func standardIsControlOptionSpace() {
        #expect(HotKeyShortcut.standard.displayString == "⌃⌥Space")
        #expect(HotKeyShortcut.standard.spokenString == "Control Option Space")
        #expect(cmdK.displayString == "⇧⌘K")
    }

    @Test func buildsFromKeyPress() {
        let made = HotKeyShortcut(keyCode: UInt16(kVK_ANSI_J), flags: [.option, .command], characters: "j")
        #expect(
            made == HotKeyShortcut(keyCode: UInt32(kVK_ANSI_J), modifiers: UInt32(optionKey | cmdKey), keyName: "J"))
        let space = HotKeyShortcut(keyCode: UInt16(kVK_Space), flags: [.control], characters: " ")
        #expect(space?.keyName == "Space")
    }

    @Test func ignoresModifierOnlyPresses() {
        #expect(HotKeyShortcut(keyCode: UInt16(kVK_Shift), flags: [.shift], characters: "") == nil)
        #expect(HotKeyShortcut(keyCode: UInt16(kVK_Command), flags: [.command], characters: "") == nil)
    }

    @Test func needsControlOptionOrCommand() {
        let plain = HotKeyShortcut(keyCode: UInt32(kVK_ANSI_A), modifiers: 0, keyName: "A")
        let shiftOnly = HotKeyShortcut(keyCode: UInt32(kVK_ANSI_A), modifiers: UInt32(shiftKey), keyName: "A")
        #expect(!plain.isUsable)
        #expect(!shiftOnly.isUsable)
        #expect(cmdK.isUsable)
    }

    @Test func savesAndLoads() {
        let defaults = freshDefaults()
        #expect(HotKeyShortcut.load(from: defaults) == .standard)
        cmdK.save(to: defaults)
        #expect(HotKeyShortcut.load(from: defaults) == cmdK)
        HotKeyShortcut.standard.save(to: defaults)
        #expect(defaults.data(forKey: HotKeyShortcut.defaultsKey) == nil)
    }

    @Test func ignoresBrokenSavedValue() {
        let defaults = freshDefaults()
        defaults.set(Data("nonsense".utf8), forKey: HotKeyShortcut.defaultsKey)
        #expect(HotKeyShortcut.load(from: defaults) == .standard)
    }
}

@MainActor
struct DashboardShortcutTests {
    @Test func changeRegistersAndSurvivesRestart() {
        let defaults = freshDefaults()
        let system = FakeSystem()
        let shortcut = DashboardShortcut(defaults: defaults, register: system.register)
        shortcut.start {}
        #expect(shortcut.isRegistered)
        #expect(shortcut.change(to: cmdK) == .changed)
        #expect(shortcut.current == cmdK)
        #expect(system.activeCount == 1)

        let restarted = DashboardShortcut(defaults: defaults, register: system.register)
        #expect(restarted.current == cmdK)
    }

    @Test func takenShortcutKeepsThePreviousOne() {
        let system = FakeSystem()
        system.taken = [cmdK.displayString]
        let shortcut = DashboardShortcut(defaults: freshDefaults(), register: system.register)
        shortcut.start {}
        #expect(shortcut.change(to: cmdK) == .taken)
        #expect(shortcut.current == .standard)
        #expect(shortcut.isRegistered)
        #expect(system.activeCount == 1)
    }

    @Test func rejectsUnusableShortcut() {
        let system = FakeSystem()
        let shortcut = DashboardShortcut(defaults: freshDefaults(), register: system.register)
        let plain = HotKeyShortcut(keyCode: UInt32(kVK_ANSI_A), modifiers: 0, keyName: "A")
        #expect(shortcut.change(to: plain) == .unusable)
        #expect(shortcut.current == .standard)
    }

    @Test func pauseAndResume() {
        let system = FakeSystem()
        let shortcut = DashboardShortcut(defaults: freshDefaults(), register: system.register)
        shortcut.start {}
        shortcut.pause()
        #expect(system.activeCount == 0)
        shortcut.resume()
        #expect(system.activeCount == 1)
        #expect(shortcut.isRegistered)
    }

    @Test func resetGoesBackToStandard() {
        let defaults = freshDefaults()
        let system = FakeSystem()
        let shortcut = DashboardShortcut(defaults: defaults, register: system.register)
        shortcut.start {}
        shortcut.change(to: cmdK)
        #expect(shortcut.reset() == .changed)
        #expect(shortcut.current == .standard)
        #expect(defaults.data(forKey: HotKeyShortcut.defaultsKey) == nil)
    }
}
