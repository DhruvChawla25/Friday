// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import AppKit
import Carbon.HIToolbox

/// A key plus modifiers for a system-wide shortcut, in the form Carbon's
/// `RegisterEventHotKey` expects. Saved in UserDefaults as JSON.
struct HotKeyShortcut: Codable, Equatable, Sendable {
    /// A virtual key code such as `kVK_Space`.
    var keyCode: UInt32
    /// Carbon modifier bits: `controlKey`, `optionKey`, `shiftKey`, `cmdKey`.
    var modifiers: UInt32
    /// What the key shows on screen, e.g. "Space" or "K".
    var keyName: String

    /// ⌃⌥Space, the shortcut Friday has always used.
    static let standard = HotKeyShortcut(
        keyCode: UInt32(kVK_Space),
        modifiers: UInt32(controlKey | optionKey),
        keyName: "Space"
    )

    static let defaultsKey = "dashboardShortcut"

    /// Shown the way macOS menus show shortcuts: ⌃⌥⇧⌘ then the key.
    var displayString: String {
        var symbols = ""
        if modifiers & UInt32(controlKey) != 0 { symbols += "⌃" }
        if modifiers & UInt32(optionKey) != 0 { symbols += "⌥" }
        if modifiers & UInt32(shiftKey) != 0 { symbols += "⇧" }
        if modifiers & UInt32(cmdKey) != 0 { symbols += "⌘" }
        return symbols + keyName
    }

    /// Spoken by VoiceOver: "Control Option Space".
    var spokenString: String {
        var words: [String] = []
        if modifiers & UInt32(controlKey) != 0 { words.append("Control") }
        if modifiers & UInt32(optionKey) != 0 { words.append("Option") }
        if modifiers & UInt32(shiftKey) != 0 { words.append("Shift") }
        if modifiers & UInt32(cmdKey) != 0 { words.append("Command") }
        words.append(keyName)
        return words.joined(separator: " ")
    }

    /// A system-wide shortcut needs ⌃, ⌥ or ⌘, otherwise it would swallow
    /// ordinary typing (Shift alone is not enough: ⇧A is just "A").
    var isUsable: Bool {
        modifiers & UInt32(controlKey | optionKey | cmdKey) != 0 && !keyName.isEmpty
    }

    /// Builds a shortcut from a key press. Returns nil for keys that are only
    /// modifiers or have no printable name.
    init?(keyCode: UInt16, flags: NSEvent.ModifierFlags, characters: String?) {
        guard let name = Self.keyName(keyCode: keyCode, characters: characters) else { return nil }
        self.init(keyCode: UInt32(keyCode), modifiers: Self.carbonModifiers(flags), keyName: name)
    }

    init(keyCode: UInt32, modifiers: UInt32, keyName: String) {
        self.keyCode = keyCode
        self.modifiers = modifiers
        self.keyName = keyName
    }

    static func carbonModifiers(_ flags: NSEvent.ModifierFlags) -> UInt32 {
        var bits: UInt32 = 0
        if flags.contains(.control) { bits |= UInt32(controlKey) }
        if flags.contains(.option) { bits |= UInt32(optionKey) }
        if flags.contains(.shift) { bits |= UInt32(shiftKey) }
        if flags.contains(.command) { bits |= UInt32(cmdKey) }
        return bits
    }

    private static let namedKeys: [Int: String] = [
        kVK_Space: "Space", kVK_Return: "Return", kVK_Tab: "Tab", kVK_Delete: "Delete",
        kVK_ForwardDelete: "⌦", kVK_Escape: "Esc", kVK_LeftArrow: "←", kVK_RightArrow: "→",
        kVK_UpArrow: "↑", kVK_DownArrow: "↓", kVK_Home: "Home", kVK_End: "End",
        kVK_PageUp: "Page Up", kVK_PageDown: "Page Down",
        kVK_F1: "F1", kVK_F2: "F2", kVK_F3: "F3", kVK_F4: "F4", kVK_F5: "F5", kVK_F6: "F6",
        kVK_F7: "F7", kVK_F8: "F8", kVK_F9: "F9", kVK_F10: "F10", kVK_F11: "F11", kVK_F12: "F12",
    ]

    private static let modifierKeys: Set<Int> = [
        kVK_Command, kVK_RightCommand, kVK_Shift, kVK_RightShift, kVK_Option, kVK_RightOption,
        kVK_Control, kVK_RightControl, kVK_CapsLock, kVK_Function,
    ]

    static func keyName(keyCode: UInt16, characters: String?) -> String? {
        let code = Int(keyCode)
        if modifierKeys.contains(code) { return nil }
        if let name = namedKeys[code] { return name }
        guard let characters, let first = characters.first, !first.isWhitespace, !first.isNewline else {
            return nil
        }
        return String(first).uppercased()
    }

    // MARK: Saving

    static func load(from defaults: UserDefaults = .standard) -> HotKeyShortcut {
        guard let data = defaults.data(forKey: defaultsKey),
            let saved = try? JSONDecoder().decode(HotKeyShortcut.self, from: data),
            saved.isUsable
        else { return .standard }
        return saved
    }

    func save(to defaults: UserDefaults = .standard) {
        if self == .standard {
            defaults.removeObject(forKey: Self.defaultsKey)
        } else if let data = try? JSONEncoder().encode(self) {
            defaults.set(data, forKey: Self.defaultsKey)
        }
    }
}
