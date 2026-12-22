// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

/// What the Calendar connection asks of macOS, so tests need no calendar permission.
@MainActor
struct CalendarSystem {
    var access: () -> CalendarSource.Access
    var summary: () -> CalendarSource.Summary?
    var requestAccess: () async -> Void
    var openSettings: () -> Void

    static func live(_ source: CalendarSource = CalendarSource()) -> CalendarSystem {
        CalendarSystem(
            access: { source.access },
            summary: { source.summary() },
            requestAccess: { _ = await source.requestAccess() },
            openSettings: { PrivacySettings.calendars.open() })
    }
}
