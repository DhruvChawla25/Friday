// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import AppKit
import SwiftUI

/// Click, then press the new shortcut. Esc cancels.
struct ShortcutRecorder: View {
    let shortcut: DashboardShortcut
    @State private var recording = false
    @State private var monitor: Any?
    @State private var message: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text("Open the dashboard")
                Spacer()
                Button(recording ? "Press a shortcut…" : shortcut.current.displayString) {
                    recording ? stop() : start()
                }
                .monospaced()
                .accessibilityLabel(
                    recording ? "Recording. Press the new shortcut, or Escape to cancel." : "Dashboard shortcut"
                )
                .accessibilityValue(recording ? "" : shortcut.current.spokenString)
                .accessibilityHint(recording ? "" : "Records a new shortcut")
                Button("Reset") { apply(shortcut.reset()) }
                    .disabled(shortcut.current == .standard)
                    .accessibilityHint("Goes back to Control Option Space")
            }
            if let message {
                Text(message).font(.caption).foregroundStyle(.secondary)
            } else if !shortcut.isRegistered {
                Text("Another app is using \(shortcut.current.displayString). Pick another shortcut, or click the orb.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
        .onDisappear(perform: stop)
        .onChange(of: message) { _, newValue in
            guard let newValue else { return }
            AccessibilityNotification.Announcement(newValue).post()
        }
    }

    private func start() {
        message = nil
        recording = true
        // The live hot key would swallow the press, so step it aside while recording.
        shortcut.pause()
        monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            if event.keyCode == 53, event.modifierFlags.intersection(.deviceIndependentFlagsMask).isEmpty {
                stop()  // Esc alone cancels.
                return nil
            }
            guard
                let candidate = HotKeyShortcut(
                    keyCode: event.keyCode,
                    flags: event.modifierFlags.intersection(.deviceIndependentFlagsMask),
                    characters: event.charactersIgnoringModifiers
                )
            else { return nil }
            stop()
            apply(shortcut.change(to: candidate), tried: candidate)
            return nil
        }
    }

    private func stop() {
        if let monitor { NSEvent.removeMonitor(monitor) }
        monitor = nil
        if recording {
            recording = false
            shortcut.resume()
        }
    }

    private func apply(_ result: DashboardShortcut.ChangeResult, tried: HotKeyShortcut? = nil) {
        switch result {
        case .changed:
            message = "Shortcut set to \(shortcut.current.displayString)."
        case .unusable:
            message = "Use ⌃, ⌥ or ⌘ with a key, so normal typing still works."
        case .taken:
            let name = tried?.displayString ?? "That shortcut"
            message = "\(name) is used by another app. Kept \(shortcut.current.displayString)."
        }
    }
}
