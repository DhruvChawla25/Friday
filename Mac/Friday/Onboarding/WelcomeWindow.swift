// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import AppKit
import SwiftUI

/// Closes with Esc and ⌘W, like Friday's other windows.
private final class WelcomeWindow: NSWindow {
    override func cancelOperation(_ sender: Any?) { close() }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        if flags == .command, event.charactersIgnoringModifiers == "w" {
            close()
            return true
        }
        return super.performKeyEquivalent(with: event)
    }
}

/// Opens the welcome in an ordinary window: it does not float over other apps
/// and does not pull Friday in front of them.
@MainActor
final class WelcomeController: NSObject, NSWindowDelegate {
    static let size = CGSize(width: 560, height: 640)

    private let connections: Connections
    private let media: MediaCenter
    private let shortcut: DashboardShortcut
    private var window: NSWindow?
    private var onClose: @MainActor (_ finished: Bool) -> Void = { _ in }
    private var finished = false
    private var model: WelcomeModel?
    private var observers: [any NSObjectProtocol] = []

    init(connections: Connections, media: MediaCenter, shortcut: DashboardShortcut) {
        self.connections = connections
        self.media = media
        self.shortcut = shortcut
    }

    /// `onClose` runs once, however the window closes. `finished` is true for the last page's button.
    func show(onClose: @escaping @MainActor (_ finished: Bool) -> Void = { _ in }) {
        if let window {
            window.makeKeyAndOrderFront(nil)
            return
        }
        self.onClose = onClose
        finished = false
        let model = WelcomeModel(system: SystemPermissions(connections: connections, media: media)) { [weak self] in
            self?.finished = true
            self?.window?.close()
        }
        let window = WelcomeWindow(
            contentRect: CGRect(origin: .zero, size: Self.size),
            styleMask: [.titled, .closable, .resizable, .fullSizeContentView], backing: .buffered, defer: false)
        window.title = String(localized: "Welcome to Friday")
        window.titleVisibility = .hidden
        window.titlebarAppearsTransparent = true
        window.appearance = NSAppearance(named: .darkAqua)
        window.isReleasedWhenClosed = false
        window.isRestorable = false
        window.contentView = NSHostingView(
            rootView: WelcomeView(
                model: model, shortcut: shortcut.current, readsWhatsApp: connections.whatsapp.isInstalled))
        window.contentMinSize = CGSize(width: 460, height: 420)
        window.setContentSize(Self.size)
        window.delegate = self
        window.center()
        self.window = window
        self.model = model
        watchForChanges()
        window.makeKeyAndOrderFront(nil)
    }

    func windowWillClose(_ notification: Notification) {
        for observer in observers {
            NotificationCenter.default.removeObserver(observer)
            NSWorkspace.shared.notificationCenter.removeObserver(observer)
        }
        observers = []
        window = nil
        model = nil
        let done = onClose
        onClose = { _ in }
        done(finished)
    }

    /// Coming back from System Settings, or opening Spotify, changes what can be connected.
    private func watchForChanges() {
        refresh()
        let workspace = NSWorkspace.shared.notificationCenter
        observers = [
            NotificationCenter.default.addObserver(
                forName: NSApplication.didBecomeActiveNotification, object: nil, queue: .main
            ) { [weak self] _ in MainActor.assumeIsolated { self?.refresh() } }
        ]
        for name in [NSWorkspace.didLaunchApplicationNotification, NSWorkspace.didTerminateApplicationNotification] {
            observers.append(
                workspace.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                    MainActor.assumeIsolated { self?.refresh() }
                })
        }
    }

    private func refresh() {
        guard let model else { return }
        Task { await model.refresh() }
    }
}
