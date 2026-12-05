// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import AppKit
import Observation

/// What is playing, from three local sources (no internet, no AI):
/// - macOS Now Playing, for any app or browser profile (SystemNowPlaying),
/// - Spotify over Apple Events,
/// - every YouTube / YouTube Music tab in Chrome and Brave, all profiles, over Apple Events.
/// Titles live in memory only and are shown in the dashboard; they are never
/// saved or logged.
///
/// Friday never launches Spotify or a browser, and never asks for permission
/// on its own: the "Connect" buttons do that.
@MainActor
@Observable
final class MediaCenter {
    private(set) var items: [MediaItem] = []
    private(set) var access: [MediaApp: AppleEventAccess] = [:]
    /// Browsers whose "Allow JavaScript from Apple Events" is off, so their
    /// YouTube tabs show the title only (the playing one still gets state and
    /// controls from macOS Now Playing).
    private(set) var javaScriptBlocked: [MediaApp] = []

    @ObservationIgnored private var spotifyItem: MediaItem?
    @ObservationIgnored private var tabItems: [MediaApp: [MediaItem]] = [:]
    @ObservationIgnored private var systemItem: SystemNowPlaying.Snapshot?
    @ObservationIgnored private var timer: Timer?
    @ObservationIgnored private var isVisible: () -> Bool = { false }
    @ObservationIgnored private var isRefreshing = false

    func isInstalled(_ app: MediaApp) -> Bool {
        NSWorkspace.shared.urlForApplication(withBundleIdentifier: app.bundleID) != nil
    }

    func isRunning(_ app: MediaApp) -> Bool {
        !NSRunningApplication.runningApplications(withBundleIdentifier: app.bundleID).isEmpty
    }

    /// Polls every 3 s while the dashboard is open; Spotify's own
    /// "playback changed" broadcast refreshes it at once.
    func start(isVisible: @escaping () -> Bool) {
        self.isVisible = isVisible
        timer = Timer.scheduledTimer(withTimeInterval: 3, repeats: true) { _ in
            MainActor.assumeIsolated {
                if self.isVisible() { self.refresh() }
            }
        }
        timer?.tolerance = 0.5
        DistributedNotificationCenter.default().addObserver(
            forName: Notification.Name("com.spotify.client.PlaybackStateChanged"), object: nil, queue: .main
        ) { _ in
            MainActor.assumeIsolated { self.refresh() }
        }
        let workspace = NSWorkspace.shared.notificationCenter
        for name in [NSWorkspace.didLaunchApplicationNotification, NSWorkspace.didTerminateApplicationNotification] {
            workspace.addObserver(forName: name, object: nil, queue: .main) { _ in
                MainActor.assumeIsolated { self.refresh() }
            }
        }
    }

    func refresh() {
        guard !isRefreshing else { return }
        isRefreshing = true
        Task {
            defer { isRefreshing = false }
            await refreshNow()
        }
    }

    /// Shows macOS's "Friday wants to control …" prompt once.
    func connect(_ app: MediaApp) async {
        // Already asking: the prompt is on screen, nothing more to do.
        guard let result = await AppleEventAccess.checkAsking(bundleID: app.bundleID, script: app.consentScript) else {
            return
        }
        access[app] = result
        if result == .denied { openAutomationSettings() }
        refresh()
    }

    func openAutomationSettings() {
        NSWorkspace.shared.open(
            URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Automation")!)
    }

    func send(_ control: MediaItem.Control, to item: MediaItem) async {
        if control == .reveal, item.browser == nil {
            reveal(bundleID: item.bundleID)
        } else if item.usesSystemControls, control != .reveal {
            let command: SystemNowPlaying.Command =
                switch control {
                case .next: .next
                case .previous: .previous
                case .playPause, .reveal: .togglePlayPause
                }
            await SystemNowPlaying.send(command)
        } else if let browser = item.browser, let window = item.chromeWindowID, let tab = item.chromeTabID {
            _ = await AppleScriptRunner.run(MediaScripts.browser(control, in: browser, window: window, tab: tab))
        } else if item.source == .spotify, let script = MediaScripts.spotify(control) {
            _ = await AppleScriptRunner.run(script)
        }
        try? await Task.sleep(for: .milliseconds(300))
        refresh()
    }

    /// For voice/typed commands: acts on what is playing, else the first item.
    func send(_ control: MediaItem.Control) async -> String {
        await refreshNow()
        guard let item = items.first(where: { $0.state == .playing }) ?? items.first else {
            return "Nothing is playing."
        }
        guard item.controls.contains(control) else {
            return "\(item.source.label) controls need the browser's Allow JavaScript from Apple Events."
        }
        await send(control, to: item)
        switch control {
        case .playPause:
            return item.state == .playing ? "Paused \(item.source.label)." : "Playing \(item.source.label)."
        case .next: return "Next on \(item.source.label)."
        case .previous: return "Previous on \(item.source.label)."
        case .reveal: return "Showing \(item.source.label)."
        }
    }

    func describeNowPlaying() async -> String {
        await refreshNow()
        guard !items.isEmpty else { return "Nothing is playing." }
        return Self.describe(items)
    }

    static func describe(_ items: [MediaItem]) -> String {
        let lines = items.prefix(3).map { item -> String in
            let state = item.state == .playing ? "Playing" : item.state == .paused ? "Paused" : "Open"
            let what = item.subtitle.map { "\(item.title) by \($0)" } ?? item.title
            return "\(state) on \(item.source.label): \(what)."
        }
        let more = items.count > 3 ? " +\(items.count - 3) more." : ""
        return lines.joined(separator: " ") + more
    }

    /// macOS Now Playing first and shown at once (it needs no permission),
    /// then Spotify and the browser tabs over Apple Events.
    private func refreshNow() async {
        systemItem = await SystemNowPlaying.read()
        publish()
        await refreshSpotify()
        for browser in MediaApp.browsers { await refreshTabs(browser) }
        publish()
    }

    private func publish() {
        items = MediaScripts.merge(
            spotify: spotifyItem, tabs: MediaApp.browsers.flatMap { tabItems[$0] ?? [] }, system: systemItem,
            appName: Self.appName)
    }

    /// "com.apple.Music" → "Music", from the installed app's own name.
    static func appName(_ bundleID: String) -> String {
        if let app = NSRunningApplication.runningApplications(withBundleIdentifier: bundleID).first,
            let name = app.localizedName
        {
            return name
        }
        if let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: bundleID) {
            return FileManager.default.displayName(atPath: url.path).replacingOccurrences(of: ".app", with: "")
        }
        return bundleID.split(separator: ".").last.map(String.init) ?? bundleID
    }

    private func reveal(bundleID: String) {
        guard !bundleID.isEmpty,
            let app = NSRunningApplication.runningApplications(withBundleIdentifier: bundleID).first
        else { return }
        app.activate()
    }

    private func currentAccess(_ app: MediaApp) async -> AppleEventAccess {
        guard isRunning(app) else { return .notRunning }
        return await AppleEventAccess.checkSilently(bundleID: app.bundleID)
    }

    private func refreshSpotify() async {
        let state = await currentAccess(.spotify)
        access[.spotify] = state
        guard state == .granted else {
            spotifyItem = nil
            return
        }
        switch await AppleScriptRunner.run(MediaScripts.spotifyRead) {
        case .success(let text): spotifyItem = MediaScripts.parseSpotify(text)
        case .failure(let failure):
            if failure.isPermissionDenied {
                access[.spotify] = .denied
                AppleEventAccess.forget(bundleID: MediaApp.spotify.bundleID)
            }
            spotifyItem = nil
        }
    }

    private func refreshTabs(_ browser: MediaApp) async {
        let state = await currentAccess(browser)
        access[browser] = state
        guard state == .granted else {
            tabItems[browser] = []
            javaScriptBlocked.removeAll { $0 == browser }
            return
        }
        switch await AppleScriptRunner.run(MediaScripts.browserRead(browser)) {
        case .success(let text):
            let reading = MediaScripts.parseBrowser(text, browser: browser)
            tabItems[browser] = reading.items
            javaScriptBlocked.removeAll { $0 == browser }
            if reading.javaScriptBlocked { javaScriptBlocked.append(browser) }
        case .failure(let failure):
            if failure.isPermissionDenied {
                access[browser] = .denied
                AppleEventAccess.forget(bundleID: browser.bundleID)
            }
            tabItems[browser] = []
        }
    }
}
