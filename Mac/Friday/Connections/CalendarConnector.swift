// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

/// Today's events. Read-only.
struct CalendarConnector: Connector {
    let id = "calendar"
    let name = "Calendar"
    let bundleID = "com.apple.iCal"
    let fallbackSymbol = "calendar"
    /// Reading the day is heavier than a badge.
    let cadence = ConnectorCadence.scheduled
    /// Events are not messages.
    let countsAsUnread = false

    var system: CalendarSystem = .live()

    var initialState: ConnectorState { state(access: .needsPrompt, summary: nil) }

    func refresh() async -> ConnectorState {
        let access = system.access()
        return state(access: access, summary: access == .granted ? system.summary() : nil)
    }

    private func state(access: CalendarSource.Access, summary: CalendarSource.Summary?) -> ConnectorState {
        ConnectorState(
            count: summary?.remainingToday, caption: Self.caption(access: access, summary: summary),
            action: action(for: access))
    }

    private static func caption(access: CalendarSource.Access, summary: CalendarSource.Summary?) -> String {
        guard let summary else { return access == .denied ? "Calendar access denied" : "Today's events" }
        guard let start = summary.nextStart, let title = summary.nextTitle else { return "nothing else today" }
        return "next \(start.formatted(date: .omitted, time: .shortened)) · \(title)"
    }

    private func action(for access: CalendarSource.Access) -> ConnectorAction? {
        switch access {
        case .granted: nil
        case .denied: ConnectorAction(title: "Allow in Settings") { _ in system.openSettings() }
        case .needsPrompt:
            ConnectorAction(title: "Connect") { connections in
                await system.requestAccess()
                await connections.refresh(self)
            }
        }
    }
}
