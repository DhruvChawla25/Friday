// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import AppKit

/// One app on the dashboard's Connected row. Adding an app is one small type
/// that says who it is and how to read its number, added to the list in `Connections`.
///
/// Connectors only read. Nothing here may send, post or change anything.
@MainActor
protocol Connector {
    /// Stable and unique, e.g. "whatsapp".
    var id: String { get }
    var name: String { get }
    /// The app whose icon the tile shows.
    var bundleID: String { get }
    /// Reads the app again. Called every few seconds for `.live` connectors, so keep it cheap.
    func refresh() async -> ConnectorState

    // Everything below has a default that suits an app with an unread badge.

    /// SF Symbol shown when the app has no icon on this Mac.
    var fallbackSymbol: String { get }
    /// What the tile shows until the first `refresh()` ends.
    var initialState: ConnectorState { get }
    var cadence: ConnectorCadence { get }
    /// Whether the count joins the total on the orb and the Dock icon.
    var countsAsUnread: Bool { get }
    /// What clicking the tile opens, if anything.
    var detail: ConnectorDetail? { get }
}

extension Connector {
    var fallbackSymbol: String { "app.badge" }
    var initialState: ConnectorState { ConnectorState(caption: "Reading \(name)…") }
    var cadence: ConnectorCadence { .live }
    var countsAsUnread: Bool { true }
    var detail: ConnectorDetail? { nil }
}

enum ConnectorCadence {
    /// Every 5 seconds, and when any app opens or quits.
    case live
    /// On `RefreshScheduler`'s terms: every 10 minutes, on wake and when an unread count changes.
    case scheduled
}

/// What a connector's tile says right now.
struct ConnectorState: Equatable {
    /// The big number, or nil when it is not known ("—").
    var count: Int?
    var caption: String
    var action: ConnectorAction?

    init(count: Int? = nil, caption: String, action: ConnectorAction? = nil) {
        self.count = count
        self.caption = caption
        self.action = action
    }

    /// The state of an app that only has an unread badge.
    static func unread(_ count: Int?, _ one: String = "unread message", _ many: String = "unread messages") -> Self {
        guard let count else { return ConnectorState(caption: "No number to read") }
        return ConnectorState(count: count, caption: count == 0 ? "No \(many)" : count == 1 ? one : many)
    }
}

/// The button on a tile, e.g. "Connect".
struct ConnectorAction: Equatable {
    let title: String
    let perform: @MainActor (Connections) async -> Void

    /// Within one connector the title says what the button does; closures cannot be compared.
    static func == (a: Self, b: Self) -> Bool { a.title == b.title }
}

/// What clicking a tile, outside its button, opens.
struct ConnectorDetail {
    let hint: String
    let show: @MainActor (Connections) -> Void
}

/// The System Settings pages where the user can give Friday access.
enum PrivacySettings: String {
    /// Privacy & Security, where "App Management" / "Files and Folders" live.
    case overview = ""
    case automation = "?Privacy_Automation"
    case calendars = "?Privacy_Calendars"

    @MainActor func open() {
        NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.preference.security" + rawValue)!)
    }
}
