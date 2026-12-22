// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import AppKit
import SwiftUI

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    let connections: Connections
    let assistant: Assistant
    let aiUsage = AIUsageMonitor()
    let core = CoreMonitor()
    private let speaker = Speaker()
    let media: MediaCenter
    private let timers = TimerStore()

    override init() {
        let connections = Connections()
        self.connections = connections
        let media = MediaCenter()
        self.media = media
        var memory = MemoryStore.standard
        #if DEBUG
            if UITestHook.isActive() { memory = UITestHook.throwawayMemory() }
        #endif
        assistant = Assistant.makeDefault(
            connections: connections, media: media, speaker: speaker, timers: timers, memory: memory)
        super.init()
    }
    private var orb: OrbController?
    private var dashboard: DashboardController?
    private let memoryGuard = MemoryGuard()
    private var talkKey: TalkKeyWatcher?
    /// The spoken conversation opened by a double-tap on Right Option.
    private lazy var conversation = ConversationController(
        listener: MicrophoneListener(), speaker: speaker, stage: MiniOrbPanel(),
        respond: { [assistant] in await assistant.submit($0, source: .conversation) })

    /// The dashboard shortcut (⌃⌥Space unless changed in Settings).
    let shortcut = DashboardShortcut()
    private lazy var welcome = WelcomeController(connections: connections, media: media, shortcut: shortcut)

    private var isHostingTests: Bool {
        ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] != nil
    }

    func applicationWillFinishLaunching(_ notification: Notification) {
        // No Dock icon and no way to take focus while hosting unit tests.
        if isHostingTests { NSApp.setActivationPolicy(.prohibited) }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        // When hosting unit tests, do nothing visible.
        guard !isHostingTests else { return }

        // Restarted by the memory guard: let the old copy finish leaving first.
        MemoryGuard.waitForPreviousCopy()
        // Only one Friday may run: a second copy hands over to the first and quits.
        if let existing = otherRunningInstance() {
            existing.activate()
            NSApp.terminate(nil)
            return
        }

        let dashboard = DashboardController(
            rootView: DashboardView(
                assistant: assistant, connections: connections, aiUsage: aiUsage, core: core,
                media: media, shortcut: shortcut,
                onMinimize: { [weak self] in self?.dashboard?.hide() }
            )
            .frame(width: DashboardPanel.size.width, height: DashboardPanel.size.height),
            presence: DashboardPresence()
        )
        self.dashboard = dashboard
        #if DEBUG
            // UI tests get the dashboard and nothing else running.
            if UITestHook.isActive() { return dashboard.show(from: nil) }
        #endif

        let orb = OrbController()
        orb.onClick = { [weak self] in self?.toggleDashboard() }
        orb.menuProvider = { [weak self] in self?.orbMenu() ?? NSMenu() }
        orb.start()
        self.orb = orb

        let firstRun = FirstRun()
        if firstRun.shouldShowWelcome {
            firstRun.markShown()
            // WhatsApp and the calendar are read only after the welcome has explained them.
            welcome.show { [weak self] finished in
                self?.connections.start()
                if finished { self?.showDashboard() }
            }
        } else {
            connections.start()
        }
        aiUsage.start { [weak dashboard] in dashboard?.isVisible ?? false }
        core.start { [weak dashboard] in dashboard?.isVisible ?? false }
        media.start { [weak dashboard] in dashboard?.isVisible ?? false }
        assistant.startPruning()
        startTimers()
        memoryGuard.start()
        observeUnreadCount()

        // The shortcut (⌃⌥Space by default) toggles the dashboard from anywhere.
        shortcut.start { [weak self] in
            self?.toggleDashboard()
        }

        let talkKey = TalkKeyWatcher(
            isTalking: { [weak self] in self?.conversation.isOpen ?? false },
            action: { [weak self] in self?.conversation.toggle() })
        talkKey.start()
        self.talkKey = talkKey
    }

    private func startTimers() {
        let bell = TimerBell(announce: { [weak self] line in
            guard let self else { return }
            // An open conversation is listening or talking: the sound and the log must do.
            assistant.announce(line, about: String(localized: "Timer"), aloud: !conversation.isOpen)
        })
        timers.onEnd = { ended in Task { await bell.ring(ended) } }
        timers.restore()
    }

    /// Clicking the Dock icon (or opening Friday again) opens the dashboard.
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        showDashboard()
        return false
    }

    func applicationDockMenu(_ sender: NSApplication) -> NSMenu? {
        let menu = NSMenu()
        menu.addItem(withTitle: "Open Friday", action: #selector(showDashboardAction), keyEquivalent: "")
        menu.addItem(withTitle: "Reset Orb Positions", action: #selector(resetOrbAction), keyEquivalent: "")
        return menu
    }

    func toggleDashboard() {
        connections.refresh()
        if dashboard?.isVisible == false {
            aiUsage.refresh()
            core.refresh()
            media.refresh()
        }
        dashboard?.toggle(from: orb?.frame)
    }

    func showDashboard() {
        connections.refresh()
        aiUsage.refresh()
        core.refresh()
        media.refresh()
        dashboard?.show(from: orb?.frame)
    }

    /// From Settings: the same welcome, any time.
    func showWelcome() { welcome.show() }

    func resetAllOrbPositions() {
        orb?.resetAllPositions()
    }

    @objc private func showDashboardAction() { showDashboard() }
    @objc private func resetOrbAction() { resetAllOrbPositions() }
    @objc private func resetOrbForAppAction() { orb?.resetPositionForCurrentApp() }
    @objc private func talkAction() { conversation.toggle() }
    @objc private func refreshAction() { connections.refresh() }
    @objc private func settingsAction() {
        NSApp.activate()
        NSApp.sendAction(Selector(("showSettingsWindow:")), to: nil, from: nil)
    }
    @objc private func quitAction() { NSApp.terminate(nil) }

    private func orbMenu() -> NSMenu {
        let menu = NSMenu()
        let items: [(String, Selector)] = [
            ("Open Friday", #selector(showDashboardAction)),
            (conversation.isOpen ? "Stop Talking" : "Talk to Friday", #selector(talkAction)),
            ("Refresh Counts", #selector(refreshAction)),
            ("Reset Position for This App", #selector(resetOrbForAppAction)),
            ("Settings…", #selector(settingsAction)),
        ]
        for (title, action) in items {
            menu.addItem(withTitle: title, action: action, keyEquivalent: "").target = self
        }
        menu.addItem(.separator())
        menu.addItem(withTitle: "Quit Friday", action: #selector(quitAction), keyEquivalent: "").target = self
        return menu
    }

    /// Keeps the orb badge and Dock badge in sync with the unread total.
    private func observeUnreadCount() {
        withObservationTracking {
            let total = connections.totalUnread
            orb?.model.unread = total
            NSApp.dockTile.badgeLabel = total > 0 ? String(total) : nil
        } onChange: { [weak self] in
            Task { @MainActor in self?.observeUnreadCount() }
        }
    }

    private func otherRunningInstance() -> NSRunningApplication? {
        guard let bundleID = Bundle.main.bundleIdentifier else { return nil }
        let current = ProcessInfo.processInfo.processIdentifier
        return NSRunningApplication.runningApplications(withBundleIdentifier: bundleID)
            .first { $0.processIdentifier != current && !$0.isTerminated }
    }
}
