// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Observation

enum WelcomePage: Int, CaseIterable, Sendable {
    case about, privacy, connect

    var title: String {
        switch self {
        case .about: String(localized: "Meet Friday")
        case .privacy: String(localized: "Your privacy")
        case .connect: String(localized: "Connect your apps")
        }
    }

    var step: String {
        String(localized: "Step \(rawValue + 1) of \(Self.allCases.count)", comment: "Position in the welcome")
    }

    var next: WelcomePage? { Self(rawValue: rawValue + 1) }
    var previous: WelcomePage? { Self(rawValue: rawValue - 1) }
}

/// The welcome's logic, without any views: which page is open, and what each
/// permission may do next.
@MainActor
@Observable
final class WelcomeModel {
    struct Row: Equatable, Identifiable {
        enum Action: Equatable { case ask, openSettings }

        let permission: Permission
        var state: PermissionState
        /// "Not now" was pressed. Friday does not bring it up again.
        var isSkipped = false

        var id: Permission { permission }

        var action: Action? {
            switch state {
            case .undecided: isSkipped ? nil : .ask
            case .refused: isSkipped ? nil : .openSettings
            case .asking, .allowed, .appClosed: nil
            }
        }

        var canSkip: Bool { action != nil }

        /// What to say besides the reason, if anything.
        var note: String? {
            switch state {
            case .allowed: String(localized: "Allowed")
            case .asking: String(localized: "Waiting for your answer…")
            case _ where isSkipped: permission.later
            case .undecided: nil
            case .refused where permission == .screenRecording:
                String(localized: "Turn it on in System Settings, then reopen Friday.")
            case .refused: String(localized: "Off. You can turn it on in System Settings.")
            case .appClosed:
                String(localized: "Open \(permission.name) first, then connect it here.", comment: "An app name")
            }
        }
    }

    private(set) var page = WelcomePage.about
    private(set) var rows: [Row] = []

    @ObservationIgnored private let system: any PermissionAsking
    @ObservationIgnored private let onFinish: @MainActor () -> Void
    /// Counts answers, so a slow check started before one cannot overwrite it.
    @ObservationIgnored private var answers = 0

    init(system: any PermissionAsking, onFinish: @escaping @MainActor () -> Void) {
        self.system = system
        self.onFinish = onFinish
    }

    /// The main button: the next page, or done.
    func advance() {
        if let next = page.next { page = next } else { onFinish() }
    }

    func goBack() {
        if let previous = page.previous { page = previous }
    }

    /// Reads every state without prompting, e.g. when you come back from System Settings.
    func refresh() async {
        let before = answers
        var fresh: [Row] = []
        for permission in Permission.all {
            guard let state = await system.state(of: permission) else { continue }
            fresh.append(Row(permission: permission, state: state))
        }
        guard before == answers, !isAsking else { return }
        rows = fresh.map { row in
            guard let old = rows.first(where: { $0.id == row.id }) else { return row }
            var row = row
            row.isSkipped = old.isSkipped
            // macOS cannot tell "no" from "not asked" for Screen Recording, so keep what was learned by asking.
            if old.state == .refused, row.permission == .screenRecording, row.state == .undecided {
                row.state = .refused
            }
            return row
        }
    }

    /// The row's button. Asks macOS at most once at a time, and only on a click.
    func act(on permission: Permission) async {
        guard let row = rows.first(where: { $0.id == permission }), let action = row.action else { return }
        switch action {
        case .openSettings: system.openSettings(for: permission)
        case .ask:
            guard !isAsking else { return }
            answers += 1
            set(permission, to: .asking)
            let answer = await system.request(permission)
            answers += 1
            set(permission, to: answer)
        }
    }

    func skip(_ permission: Permission) {
        guard let index = rows.firstIndex(where: { $0.id == permission }), rows[index].canSkip else { return }
        rows[index].isSkipped = true
    }

    private var isAsking: Bool { rows.contains { $0.state == .asking } }

    private func set(_ permission: Permission, to state: PermissionState) {
        guard let index = rows.firstIndex(where: { $0.id == permission }) else { return }
        rows[index].state = state
    }
}
