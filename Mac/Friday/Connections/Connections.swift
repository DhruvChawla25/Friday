// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import AppKit
import EventKit
import Observation

/// Live unread counts and schedule for the dashboard and the orb badge.
/// Each app is a `Connector`; this decides when they are read and keeps what they said.
@MainActor
@Observable
final class Connections {
    static let showNamesKey = "whatsappShowNames"

    /// Every connected app, in the order the dashboard shows them.
    let connectors: [any Connector]
    /// Also in `connectors`; the pop-up and the "check whatsapp" command need its chats.
    let whatsapp: WhatsAppConnector

    private var states: [String: ConnectorState] = [:]
    @ObservationIgnored private var refreshing: Set<String> = []
    @ObservationIgnored private var timer: Timer?
    /// The heavier checks (today's calendar): every 10 minutes, on wake and on new messages.
    @ObservationIgnored private var scheduler: RefreshScheduler?

    /// To connect a new app, add its connector to `others`.
    init(
        whatsapp: WhatsAppConnector = WhatsAppConnector(), others: [any Connector] = [CalendarConnector()],
        scheduler: RefreshScheduler? = nil
    ) {
        self.whatsapp = whatsapp
        connectors = [whatsapp] + others
        self.scheduler = scheduler
    }

    func state(of connector: any Connector) -> ConnectorState {
        states[connector.id] ?? connector.initialState
    }

    var totalUnread: Int {
        connectors.filter(\.countsAsUnread).reduce(0) { $0 + (state(of: $1).count ?? 0) }
    }

    func start() {
        refreshAll(.live)
        let scheduler = RefreshScheduler { [weak self] _ in self?.refreshAll(.scheduled) }
        scheduler.start()
        self.scheduler = scheduler
        // Live reads are small local queries, so poll often for a live feel.
        timer = Timer.scheduledTimer(withTimeInterval: 5, repeats: true) { _ in
            MainActor.assumeIsolated { self.refreshAll(.live) }
        }
        timer?.tolerance = 1

        let workspace = NSWorkspace.shared.notificationCenter
        // WhatsApp (or Chrome) opening or quitting changes where unread counts come from.
        // Waking is handled by the scheduler, which also refreshes the calendar.
        for name in [NSWorkspace.didLaunchApplicationNotification, NSWorkspace.didTerminateApplicationNotification] {
            workspace.addObserver(forName: name, object: nil, queue: .main) { _ in
                MainActor.assumeIsolated { self.refreshAll(.live) }
            }
        }
        NotificationCenter.default.addObserver(forName: .EKEventStoreChanged, object: nil, queue: .main) { _ in
            MainActor.assumeIsolated { self.refresh() }
        }
    }

    /// Refreshes everything now, e.g. when the dashboard opens.
    func refresh() {
        for connector in connectors { Task { await refresh(connector) } }
    }

    private func refreshAll(_ cadence: ConnectorCadence) {
        for connector in connectors where connector.cadence == cadence { Task { await refresh(connector) } }
    }

    /// Reads one app again. Skipped while its last read is still running.
    func refresh(_ connector: any Connector) async {
        guard refreshing.insert(connector.id).inserted else { return }
        defer { refreshing.remove(connector.id) }
        publish(await connector.refresh(), from: connector)
    }

    private func publish(_ state: ConnectorState, from connector: any Connector) {
        let old = states[connector.id]
        guard state != old else { return }
        states[connector.id] = state
        // A changed unread count means something arrived: run the heavier checks too.
        if connector.countsAsUnread, state.count != old?.count { scheduler?.badgeChanged() }
    }

    /// Friday's reply to "check whatsapp" / "open whatsapp". The tile follows.
    func checkWhatsApp(staysInFront: Bool) async -> String {
        let reply = await whatsapp.check(staysInFront: staysInFront)
        publish(whatsapp.state, from: whatsapp)
        return reply
    }
}
