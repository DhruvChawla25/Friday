// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import AVFoundation
import AppKit
import CoreGraphics
import EventKit

/// The real permissions. Each request is the one the feature itself makes.
@MainActor
final class SystemPermissions: PermissionAsking {
    private let connections: Connections
    private let media: MediaCenter
    private let microphone: any AudioCapturing = Microphone()

    init(connections: Connections, media: MediaCenter) {
        self.connections = connections
        self.media = media
    }

    func state(of permission: Permission) async -> PermissionState? {
        switch permission {
        case .calendar: Self.state(CalendarSource.Access(EKEventStore.authorizationStatus(for: .event)))
        case .microphone: Self.state(AVAudioApplication.shared.recordPermission)
        case .screenRecording: CGPreflightScreenCaptureAccess() ? .allowed : .undecided
        case .automation(let app):
            if !media.isInstalled(app) {
                nil
            } else if !media.isRunning(app) {
                .appClosed
            } else {
                Self.state(await AppleEventAccess.checkSilently(bundleID: app.bundleID))
            }
        }
    }

    func request(_ permission: Permission) async -> PermissionState {
        switch permission {
        case .calendar:
            await CalendarSystem.live().requestAccess()
            // Only the calendar: WhatsApp is not read until the welcome closes.
            if let calendar = connections.connectors.first(where: { $0 is CalendarConnector }) {
                await connections.refresh(calendar)
            }
        case .microphone:
            _ = await microphone.isAllowed()
        case .screenRecording:
            return CGRequestScreenCaptureAccess() ? .allowed : .refused
        case .automation(let app):
            // The prompt comes from a real AppleScript, which would open a closed app.
            guard media.isRunning(app) else { return .appClosed }
            // Not MediaCenter.connect: that opens System Settings after a "Don't Allow".
            let answer = await AppleEventAccess.checkAsking(bundleID: app.bundleID, script: app.consentScript)
            media.refresh()
            return answer.map(Self.state) ?? .undecided
        }
        return await state(of: permission) ?? .undecided
    }

    func openSettings(for permission: Permission) {
        let pane =
            switch permission {
            case .calendar: "Privacy_Calendars"
            case .microphone: "Privacy_Microphone"
            case .screenRecording: "Privacy_ScreenCapture"
            case .automation: "Privacy_Automation"
            }
        NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.preference.security?\(pane)")!)
    }

    static func state(_ access: CalendarSource.Access) -> PermissionState {
        switch access {
        case .granted: .allowed
        case .denied: .refused
        case .needsPrompt: .undecided
        }
    }

    static func state(_ permission: AVAudioApplication.recordPermission) -> PermissionState {
        switch permission {
        case .granted: .allowed
        case .denied: .refused
        case .undetermined: .undecided
        @unknown default: .undecided
        }
    }

    static func state(_ access: AppleEventAccess) -> PermissionState {
        switch access {
        case .granted: .allowed
        case .denied: .refused
        case .notDetermined: .undecided
        case .notRunning: .appClosed
        }
    }
}
