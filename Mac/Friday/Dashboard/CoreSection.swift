// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import SwiftUI

/// "Friday Core": what waits for you, the task queue, and each AI's limit.
struct CoreSection: View {
    let monitor: CoreMonitor

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.m) {
            SectionLabel(text: "Friday Core")
            switch monitor.state {
            case .checking: note("Looking for Friday Core…")
            case .notRunning: note("Core is not running. Everything else in Friday works without it.")
            case .blocked(let reason): note(reason)
            case .online(let snapshot): content(snapshot)
            }
        }
    }

    @ViewBuilder private func content(_ snapshot: CoreMonitor.Snapshot) -> some View {
        ForEach(Array(snapshot.approvals.enumerated()), id: \.offset) { _, approval in
            ApprovalCard(
                approval: approval, request: snapshot.tasks.first { $0.id == approval.taskId }?.request,
                isBusy: monitor.answering.contains(approval.taskId),
                approve: { Task { await monitor.approve(approval.taskId) } },
                reject: { Task { await monitor.reject(approval.taskId) } })
        }
        if let problem = monitor.problem {
            Text(problem).font(.system(size: 11)).foregroundStyle(Theme.amber)
        }
        let tasks = snapshot.visibleTasks()
        if tasks.isEmpty {
            note("No tasks yet.")
        } else {
            TimelineView(.everyMinute) { context in
                VStack(spacing: Theme.Space.s) {
                    ForEach(tasks) { TaskRow(task: $0, now: context.date) }
                }
            }
            .cardBackground()
        }
        if !snapshot.installedAgents.isEmpty {
            VStack(spacing: Theme.Space.s) {
                ForEach(snapshot.installedAgents) { AgentRow(agent: $0) }
            }
            .cardBackground()
        }
    }

    private func note(_ text: String) -> some View {
        Text(text).font(.system(size: 11)).foregroundStyle(Theme.textSecondary)
    }
}

private struct ApprovalCard: View {
    let approval: CoreApproval
    let request: String?
    let isBusy: Bool
    let approve: () -> Void
    let reject: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s) {
            Text("Task \(approval.taskId) wants your OK: \(approval.kind.replacing("_", with: " "))")
                .font(.system(size: 12, weight: .semibold))
            // In full and selectable: this is exactly what you are agreeing to.
            Text(approval.detail)
                .font(Theme.Font.mono)
                .foregroundStyle(Theme.amber)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
            if let request {
                Text(request).font(.system(size: 11)).foregroundStyle(Theme.textSecondary).lineLimit(2)
            }
            HStack(spacing: Theme.Space.s) {
                Button("Approve", action: approve).buttonStyle(.borderedProminent).tint(Theme.orange)
                Button("Reject", action: reject).buttonStyle(.bordered)
                if isBusy { ProgressView().controlSize(.mini) }
            }
            .controlSize(.small)
            .disabled(isBusy)
        }
        .cardBackground(border: Theme.orange.opacity(0.45))
        .accessibilityElement(children: .contain)
    }
}

private struct TaskRow: View {
    let task: CoreTask
    let now: Date

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s) {
            Circle().fill(color).frame(width: 6, height: 6)
            VStack(alignment: .leading, spacing: 2) {
                Text(task.request).font(.system(size: 12)).lineLimit(1)
                Text(detail).font(.system(size: 10)).foregroundStyle(Theme.textSecondary).lineLimit(1)
            }
            Spacer(minLength: Theme.Space.s)
            Text(UsageFormat.ago(task.updated, now: now))
                .font(.system(size: 10, design: .monospaced))
                .foregroundStyle(Theme.textSecondary)
        }
        .help(task.result ?? task.request)
        .accessibilityElement(children: .combine)
    }

    private var detail: String {
        [task.state.label, task.agent].compactMap(\.self).joined(separator: " · ")
    }

    private var color: Color {
        switch task.state {
        case .done: Theme.online
        case .failed: Theme.badge
        case .waitingForYou: Theme.orange
        case .planning, .running, .checking: Theme.amber
        case .queued, .cancelled, .other: Theme.textSecondary
        }
    }
}

private struct AgentRow: View {
    let agent: CoreAgent

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text(agent.name).font(.system(size: 12))
                Spacer(minLength: Theme.Space.s)
                Text(agent.limitText).font(.system(size: 10)).foregroundStyle(Theme.textSecondary)
            }
            if let fraction = agent.usedFraction { UsageBar(fraction: fraction) }
        }
        .accessibilityElement(children: .combine)
    }
}

extension View {
    fileprivate func cardBackground(border: Color = Theme.hairline) -> some View {
        padding(Theme.Space.m)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: Theme.corner, style: .continuous).fill(Color.white.opacity(0.035))
            )
            .overlay(
                RoundedRectangle(cornerRadius: Theme.corner, style: .continuous).strokeBorder(border, lineWidth: 1))
    }
}
