// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// The macOS permissions Friday really uses, in the order the welcome lists them.
/// The orb, the shortcut and the talk key need none, so they are not here.
enum Permission: Hashable, Sendable {
    case calendar, microphone, screenRecording
    case automation(MediaApp)

    static let all: [Permission] = [.calendar, .microphone, .screenRecording] + MediaApp.allCases.map(automation)

    var name: String {
        switch self {
        case .calendar: String(localized: "Calendar")
        case .microphone: String(localized: "Microphone")
        case .screenRecording: String(localized: "Screen Recording")
        case .automation(let app): app.name
        }
    }

    var symbol: String {
        switch self {
        case .calendar: "calendar"
        case .microphone: "mic.fill"
        case .screenRecording: "camera.viewfinder"
        case .automation(.spotify): "music.note"
        case .automation: "play.rectangle.fill"
        }
    }

    /// Why Friday asks, in one sentence. Keep in step with docs/PRIVACY.md.
    var reason: String {
        switch self {
        case .calendar:
            String(localized: "Shows how many events you have left today and what is next; the app never changes them.")
        case .microphone:
            String(
                localized:
                    "Hears you only while you talk with Friday; speech becomes text on this Mac and audio is never saved."
            )
        case .screenRecording:
            String(localized: "Takes a screenshot or a snip only when you ask, and saves it to your Desktop.")
        case .automation(.spotify):
            String(localized: "Shows what is playing, and plays, pauses or skips when you ask.")
        case .automation(.chrome):
            String(
                localized:
                    "Shows and controls what your YouTube tabs play and, without WhatsApp for Mac, reads WhatsApp Web's unread number from its tab title."
            )
        case .automation(.brave):
            String(localized: "Shows what your YouTube tabs play, and controls them when you ask.")
        }
    }

    /// Where to find it again after "Not now".
    var later: String {
        switch self {
        case .calendar: String(localized: "Skipped. Connect it any time from the Calendar tile.")
        case .microphone: String(localized: "Skipped. macOS asks the first time you talk to Friday.")
        case .screenRecording: String(localized: "Skipped. macOS asks the first time you take a screenshot.")
        case .automation(let app):
            String(localized: "Skipped. Connect \(app.name) any time from Now playing.", comment: "An app name")
        }
    }
}

enum PermissionState: Equatable, Sendable {
    /// Not decided yet: the button brings up macOS's own prompt.
    case undecided
    case asking
    case allowed
    /// macOS will not ask again; only System Settings can change it.
    case refused
    /// The app to connect is installed but closed, and Friday does not open it.
    case appClosed
}

/// macOS's side of the welcome, or a stand-in for tests.
@MainActor
protocol PermissionAsking: AnyObject {
    /// Never prompts. Nil when it makes no sense on this Mac (the app is not installed).
    func state(of permission: Permission) async -> PermissionState?
    /// Shows macOS's prompt and waits for the answer.
    func request(_ permission: Permission) async -> PermissionState
    func openSettings(for permission: Permission)
}
