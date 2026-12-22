// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Observation

/// Unread WhatsApp chats:
/// - WhatsApp for Mac installed: Friday reads unread counts straight from
///   WhatsApp's own database on this Mac, read-only, every few seconds.
///   No internet, no screen recording, nothing is ever sent or changed.
/// - Not installed: the unread number in a WhatsApp Web tab's title in
///   Chrome (titles only, via Apple Events).
@MainActor
@Observable
final class WhatsAppConnector: Connector {
    enum Status: Equatable {
        case notConnected
        case denied
        case unavailable(String)
        case connected
    }

    let id = "whatsapp"
    let name = "WhatsApp"
    let fallbackSymbol = "message.fill"
    var bundleID: String { isInstalled ? WhatsAppSystem.bundleID : ChromeTabs.bundleID }

    private(set) var status: Status = .notConnected
    /// The latest reading of WhatsApp's database. In memory only.
    private(set) var report: WhatsAppDatabase.Report?
    /// The WhatsApp Web tab in Chrome, used when WhatsApp for Mac is not installed.
    private(set) var web: WhatsAppWebFallback.State?

    @ObservationIgnored private let system: WhatsAppSystem
    @ObservationIgnored private var isReadingDatabase = false
    @ObservationIgnored private var lastWebRefresh = Date.distantPast

    init(system: WhatsAppSystem = .live) {
        self.system = system
    }

    var isInstalled: Bool { system.isInstalled() }
    var showsNames: Bool { system.showsNames() }

    var webUnread: Int? {
        if case .unread(let count) = web { return count }
        return nil
    }

    // MARK: - Tile

    var initialState: ConnectorState { state }

    var state: ConnectorState {
        ConnectorState(
            count: Self.combinedUnread(database: report?.unreadChats, web: webUnread), caption: caption, action: action)
    }

    var detail: ConnectorDetail? {
        ConnectorDetail(hint: "Show every unread chat") { WhatsAppUnreadPopup.shared.show(connections: $0) }
    }

    /// Unread chats: from WhatsApp's database, else WhatsApp Web's title.
    nonisolated static func combinedUnread(database: Int?, web: Int?) -> Int? {
        database ?? web
    }

    private var action: ConnectorAction? {
        if isInstalled {
            switch status {
            case .denied: return ConnectorAction(title: "Allow access") { [system] _ in system.openSettings(.overview) }
            case .unavailable:
                return ConnectorAction(title: "Open WhatsApp") { _ = await $0.checkWhatsApp(staysInFront: true) }
            case .connected, .notConnected: return nil
            }
        }
        switch web {
        case .needsPermission:
            return ConnectorAction(title: "Connect Chrome") { [system] connections in
                if await system.askForChrome() == .denied { system.openSettings(.automation) }
                connections.refresh()
            }
        case .denied:
            return ConnectorAction(title: "Allow in Settings") { [system] _ in system.openSettings(.automation) }
        case .chromeClosed, .noTab:
            return ConnectorAction(title: "Open WhatsApp Web") { [system] _ in system.openWhatsAppWeb() }
        case .noChrome, .unread, nil: return nil
        }
    }

    private var caption: String {
        if let report { return Self.caption(for: report, names: showsNames) }
        if let webUnread {
            return webUnread == 1 ? "unread chat (WhatsApp Web)" : "unread chats (WhatsApp Web)"
        }
        switch status {
        case .denied: return "macOS blocked Friday from WhatsApp's data. Allow it, then reopen Friday"
        case .unavailable(let reason): return reason
        case .notConnected:
            return isInstalled ? "Reading WhatsApp…" : "Connect Chrome to count unread chats from WhatsApp Web"
        case .connected: return "No unread chats"
        }
    }

    static func caption(for report: WhatsAppDatabase.Report, names: Bool) -> String {
        guard report.unreadChats > 0 else { return "No unread chats" }
        let label = report.unreadChats == 1 ? "unread chat" : "unread chats"
        let muted = report.mutedChats > 0 ? " · \(report.mutedChats) muted" : ""
        guard names else { return "\(label) · \(report.unreadMessages) messages" + muted }
        let latest = report.chats.prefix(2).map { $0.name ?? "Unknown" }
        let more = report.unreadChats > 2 ? " +\(report.unreadChats - 2)" : ""
        return "\(label): " + latest.joined(separator: ", ") + more
    }

    // MARK: - Commands

    /// Reads WhatsApp's unread chats and returns Friday's reply. Used by the
    /// "check whatsapp" / "open whatsapp" commands.
    func check(staysInFront: Bool) async -> String {
        guard isInstalled else {
            let state = refreshWeb()
            if staysInFront, system.isChromeInstalled(), state == .chromeClosed || state == .noTab {
                system.openWhatsAppWeb()
                return "WhatsApp is not installed. Opened WhatsApp Web in Chrome."
            }
            return WhatsAppWebFallback.reply(for: state)
        }
        if staysInFront { system.openWhatsApp() }
        let prefix = staysInFront ? "Opened WhatsApp. " : ""
        _ = await refresh()
        guard let report else {
            if case .unavailable(let reason) = status { return prefix + reason + "." }
            return prefix + "Could not read WhatsApp right now."
        }
        return prefix + Self.describe(report, names: showsNames)
    }

    static func describe(_ report: WhatsAppDatabase.Report, names: Bool, limit: Int = 5) -> String {
        guard report.unreadChats > 0 else { return "WhatsApp: no unread chats." }
        let chats = report.unreadChats == 1 ? "1 unread chat" : "\(report.unreadChats) unread chats"
        let messages = report.unreadMessages == 1 ? "1 message" : "\(report.unreadMessages) messages"
        var reply = "WhatsApp: \(chats), \(messages)."
        if report.mutedChats > 0 { reply += " \(report.mutedChats) muted." }
        if names {
            let list = report.chats.prefix(limit).map { chat -> String in
                let name = chat.name ?? "Unknown chat"
                return chat.count > 0 ? "\(name) (\(chat.count))" : name
            }
            let more = report.unreadChats > limit ? ", +\(report.unreadChats - limit) more" : ""
            reply += " Latest: " + list.joined(separator: ", ") + more + "."
        }
        return reply
    }

    // MARK: - Reading

    func refresh() async -> ConnectorState {
        guard isInstalled else {
            report = nil
            // Asking Chrome is an Apple Event; every 15 s is plenty.
            if system.now().timeIntervalSince(lastWebRefresh) >= 15 {
                lastWebRefresh = system.now()
                refreshWeb()
            }
            return state
        }
        web = nil
        guard !isReadingDatabase else { return state }
        isReadingDatabase = true
        defer { isReadingDatabase = false }
        switch await system.read(showsNames) {
        case .success(let reading):
            report = reading
            status = .connected
        case .failure(.notFound):
            report = nil
            status = .unavailable("Open WhatsApp and sign in once")
        case .failure(.blocked):
            report = nil
            status = .denied
        case .failure(.unreadable):
            // WhatsApp may be mid-write; keep the last good reading.
            if report == nil { status = .unavailable("Could not read WhatsApp's data") }
        }
        return state
    }

    /// Fallback: reads the unread number from a WhatsApp Web tab title in Chrome.
    @discardableResult
    private func refreshWeb() -> WhatsAppWebFallback.State {
        let state = system.readWeb()
        web = state
        switch state {
        case .unread: status = .connected
        case .needsPermission: status = .notConnected
        case .denied: status = .denied
        case .noChrome: status = .unavailable("WhatsApp is not installed")
        case .chromeClosed: status = .unavailable("Open WhatsApp Web in Chrome")
        case .noTab: status = .unavailable("No WhatsApp Web tab in Chrome")
        }
        return state
    }
}
