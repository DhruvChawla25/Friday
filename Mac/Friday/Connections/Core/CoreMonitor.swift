// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Observation

/// Core's tasks, agents and limits for the dashboard, and your answers to what
/// it asks. Refreshes when the dashboard opens and every few seconds while it stays open.
@MainActor
@Observable
final class CoreMonitor {
    struct Snapshot: Equatable {
        var tasks: [CoreTask] = []
        var approvals: [CoreApproval] = []
        var agents: [CoreAgent] = []

        /// Everything unfinished, then the newest finished ones, up to `limit` rows.
        func visibleTasks(limit: Int = 6) -> [CoreTask] {
            let unfinished = tasks.filter { !$0.state.isFinished }
            return Array((unfinished + tasks.filter(\.state.isFinished)).prefix(max(limit, unfinished.count)))
        }

        var installedAgents: [CoreAgent] { agents.filter(\.installed) }
    }

    enum State: Equatable {
        /// Not asked yet.
        case checking
        case notRunning
        /// Friday will not talk to it; the text says why.
        case blocked(String)
        case online(Snapshot)
    }

    private(set) var state: State = .checking
    /// Tasks whose approve or reject is on its way, so the buttons cannot fire twice.
    private(set) var answering: Set<Int> = []
    /// Why the last approve or reject did not work.
    private(set) var problem: String?

    @ObservationIgnored private let connector: any CoreConnecting
    @ObservationIgnored private var timer: Timer?
    @ObservationIgnored private var isRefreshing = false
    @ObservationIgnored private var isVisible: () -> Bool = { false }

    init(connector: any CoreConnecting = CoreConnector()) {
        self.connector = connector
    }

    func start(isVisible: @escaping () -> Bool) {
        self.isVisible = isVisible
        timer = Timer.scheduledTimer(withTimeInterval: 5, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                if let self, self.isVisible() { self.refresh() }
            }
        }
        timer?.tolerance = 1
    }

    func refresh() {
        guard !isRefreshing else { return }
        Task { await reload() }
    }

    func reload() async {
        guard !isRefreshing else { return }
        isRefreshing = true
        defer { isRefreshing = false }
        let new: State
        do throws(CoreLink.Failure) {
            new = .online(
                Snapshot(
                    tasks: try await ask(.tasks), approvals: try await ask(.approvals), agents: try await ask(.status)))
        } catch {
            new = Self.state(for: error)
        }
        // Unchanged data must not redraw the dashboard.
        if new != state { state = new }
    }

    func approve(_ taskID: Int) async { await answer(taskID, with: .approve(taskID)) }
    func reject(_ taskID: Int) async { await answer(taskID, with: .reject(taskID)) }

    private func answer(_ taskID: Int, with request: CoreLink.Request) async {
        guard answering.insert(taskID).inserted else { return }
        defer { answering.remove(taskID) }
        do throws(CoreLink.Failure) {
            let _: CoreTask = try await ask(request)
            problem = nil
        } catch {
            problem =
                switch error {
                case .refused(let reason): "Core said: \(reason)."
                default: "Core did not confirm that. Check the task before trying again."
                }
        }
        // A refresh already under way may have read the list before this answer.
        while isRefreshing { try? await Task.sleep(for: .milliseconds(50)) }
        await reload()
    }

    private func ask<Result: Decodable>(_ request: CoreLink.Request) async throws(CoreLink.Failure) -> Result {
        try CoreLink.decode(from: try await connector.send(request))
    }

    static func state(for failure: CoreLink.Failure) -> State {
        switch failure {
        case .notRunning: .notRunning
        case .unsignedApp:
            .blocked("This copy of Friday is not signed, so it cannot check that Core is genuine.")
        case .untrusted: .blocked("Core is not signed by the same person as Friday, so Friday will not use it.")
        case .badReply: .blocked("Core answered in a way Friday does not understand. It may be another version.")
        case .refused(let reason): .blocked("Core could not answer: \(reason).")
        }
    }
}
