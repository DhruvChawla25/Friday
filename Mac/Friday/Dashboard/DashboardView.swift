// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import SwiftUI

struct DashboardView: View {
    let assistant: Assistant
    let connections: Connections
    let aiUsage: AIUsageMonitor
    let core: CoreMonitor
    let media: MediaCenter
    let shortcut: DashboardShortcut
    var onMinimize: () -> Void = {}
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(DashboardPresence.self) private var presence: DashboardPresence?

    var body: some View {
        VStack(spacing: 0) {
            DashboardHeader(connections: connections, onMinimize: onMinimize)
            hairline
            ScrollView {
                VStack(alignment: .leading, spacing: Theme.Space.l) {
                    if let latest = assistant.latest {
                        LatestReply(exchange: latest, onClear: assistant.clearLog)
                    }
                    ConnectedSection(connections: connections)
                    MediaSection(media: media)
                    AIUsageSection(monitor: aiUsage)
                    CoreSection(monitor: core)
                    if !assistant.history.isEmpty {
                        HistoryLog(exchanges: assistant.history)
                    }
                }
                .padding(Theme.Space.xl)
            }
            .scrollIndicators(.never)
            hairline
            CommandBar(assistant: assistant, shortcut: shortcut)
        }
        .foregroundStyle(Theme.textPrimary)
        .background {
            if reduceTransparency {
                // Reduce Transparency: one solid colour, no see-through star layer.
                Theme.ink
            } else {
                ZStack {
                    Theme.backgroundGradient
                    StarfieldView(paused: !(presence?.isShown ?? true))
                        .opacity(0.5)
                        .allowsHitTesting(false)
                }
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: 20, style: .continuous))
        .overlay {
            RoundedRectangle(cornerRadius: 20, style: .continuous)
                .strokeBorder(
                    LinearGradient(
                        colors: [Theme.orange.opacity(0.45), Theme.hairline], startPoint: .top, endPoint: .bottom),
                    lineWidth: 1
                )
        }
        .environment(\.colorScheme, .dark)
    }

    private var hairline: some View {
        Rectangle().fill(Theme.hairline).frame(height: 1)
    }
}

private struct DashboardHeader: View {
    let connections: Connections
    let onMinimize: () -> Void
    @Environment(DashboardPresence.self) private var presence: DashboardPresence?

    var body: some View {
        HStack(spacing: Theme.Space.m) {
            RibbonView(segments: 64, showsOrbits: true, showsStars: false, paused: !(presence?.isShown ?? true))
                .frame(width: 64, height: 64)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 3) {
                Text("FRIDAY")
                    .font(Theme.Font.title)
                    .tracking(5)
                    .accessibilityLabel("Friday")
                    .accessibilityAddTraits(.isHeader)
                HStack(spacing: 6) {
                    Circle().fill(Theme.online).frame(width: 6, height: 6)
                    Text("SYS: ONLINE  ·  OFFLINE MODE  ·  NO NETWORK")
                        .font(Theme.Font.label)
                        .tracking(1.2)
                        .foregroundStyle(Theme.textSecondary)
                }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel("Status: online, offline mode, no network")
                HStack(spacing: 6) {
                    Circle()
                        .fill(AIStatus.current.isReady ? Theme.online : Theme.amber)
                        .frame(width: 6, height: 6)
                    Text(AIStatus.current.label)
                        .font(Theme.Font.label)
                        .tracking(1.2)
                        .foregroundStyle(Theme.textSecondary)
                }
                .help(AIStatus.current.detail)
                .accessibilityElement(children: .combine)
                .accessibilityHint(AIStatus.current.detail)
            }
            Spacer()
            TimelineView(.everyMinute) { context in
                VStack(alignment: .trailing, spacing: 2) {
                    Text(context.date.formatted(date: .omitted, time: .shortened))
                        .font(.system(size: 20, weight: .medium, design: .monospaced))
                        .foregroundStyle(Theme.amber)
                    Text(context.date.formatted(.dateTime.weekday(.wide).day().month(.abbreviated)).uppercased())
                        .font(Theme.Font.label)
                        .tracking(1.2)
                        .foregroundStyle(Theme.textSecondary)
                }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(context.date.formatted(.dateTime.weekday(.wide).day().month(.wide).hour().minute()))
            }
            HeaderMenu(connections: connections)
            MinimizeButton(action: onMinimize)
        }
        .padding(.horizontal, Theme.Space.xl)
        .padding(.vertical, Theme.Space.l)
    }
}

private struct HeaderMenu: View {
    let connections: Connections

    var body: some View {
        Menu {
            Button("Refresh") { connections.refresh() }
            SettingsLink { Text("Settings…") }
            Divider()
            Button("Quit Friday") { NSApp.terminate(nil) }
        } label: {
            Image(systemName: "ellipsis")
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(Theme.textSecondary)
                .frame(width: 26, height: 26)
                .contentShape(Rectangle())
        }
        .menuStyle(.borderlessButton)
        .menuIndicator(.hidden)
        .fixedSize()
        .accessibilityLabel("More")
        .accessibilityHint("Refresh, Settings and Quit")
    }
}

private struct MinimizeButton: View {
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: "minus")
                .font(.system(size: 13, weight: .bold))
                .foregroundStyle(Theme.textSecondary)
                .frame(width: 26, height: 26)
                .background(Circle().fill(Color.white.opacity(0.06)))
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .help("Minimize (Esc)")
        .accessibilityLabel("Minimize")
        .accessibilityHint("Hides the dashboard. Escape does the same.")
    }
}

/// The most recent command and its reply, shown first.
private struct LatestReply: View {
    let exchange: Assistant.Exchange
    let onClear: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s) {
            HStack {
                SectionLabel(text: "Latest")
                Spacer()
                Text(exchange.date.formatted(date: .omitted, time: .shortened))
                    .font(Theme.Font.label)
                    .foregroundStyle(Theme.textSecondary)
                Button("Clear", action: onClear)
                    .buttonStyle(.plain)
                    .font(Theme.Font.label)
                    .foregroundStyle(Theme.textSecondary)
                    .padding(.leading, Theme.Space.s)
                    .accessibilityLabel("Clear replies")
                    .accessibilityHint("Clears the latest reply and the history")
            }
            VStack(alignment: .leading, spacing: 6) {
                Text("› \(exchange.request)")
                    .font(Theme.Font.mono)
                    .foregroundStyle(Theme.amber)
                    .accessibilityLabel("You: \(exchange.request)")
                Text(exchange.reply)
                    .font(.system(size: 15))
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("dashboard.latestReply")
            }
            .padding(Theme.Space.m)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: Theme.corner, style: .continuous)
                    .fill(Theme.inkRaised.opacity(0.85))
            )
            .overlay(
                RoundedRectangle(cornerRadius: Theme.corner, style: .continuous)
                    .strokeBorder(Theme.orange.opacity(0.35), lineWidth: 1)
            )
        }
    }
}

/// Earlier exchanges, newest first. Entries expire after 24 hours.
private struct HistoryLog: View {
    let exchanges: [Assistant.Exchange]
    @State private var isExpanded = false

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s) {
            Button {
                withAnimation(.easeOut(duration: 0.15)) { isExpanded.toggle() }
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: "chevron.right")
                        .font(.system(size: 9, weight: .bold))
                        .rotationEffect(.degrees(isExpanded ? 90 : 0))
                    SectionLabel(text: "History  ·  \(exchanges.count)")
                    Spacer()
                    Text("CLEARS AFTER 24 H")
                        .font(Theme.Font.label)
                        .tracking(1.2)
                        .foregroundStyle(Theme.textSecondary)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .foregroundStyle(Theme.textSecondary)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("History, \(exchanges.count) \(exchanges.count == 1 ? "entry" : "entries")")
            .accessibilityValue(isExpanded ? "Expanded" : "Collapsed")
            .accessibilityHint("Entries clear after 24 hours")
            .accessibilityAddTraits(.isButton)

            if isExpanded {
                ForEach(exchanges) { exchange in
                    VStack(alignment: .leading, spacing: 3) {
                        HStack {
                            Text("› \(exchange.request)")
                                .font(Theme.Font.mono)
                                .foregroundStyle(Theme.amber.opacity(0.85))
                            Spacer()
                            Text(exchange.date.formatted(date: .omitted, time: .shortened))
                                .font(Theme.Font.label)
                                .foregroundStyle(Theme.textSecondary)
                        }
                        Text(exchange.reply)
                            .font(Theme.Font.body)
                            .foregroundStyle(Theme.textPrimary.opacity(0.8))
                            .textSelection(.enabled)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(
                        "You: \(exchange.request). Friday: \(exchange.reply). \(exchange.date.formatted(date: .omitted, time: .shortened))"
                    )
                }
            }
        }
    }
}

private struct CommandBar: View {
    let assistant: Assistant
    let shortcut: DashboardShortcut
    @State private var draft = ""
    @FocusState private var focused: Bool

    var body: some View {
        HStack(spacing: Theme.Space.s) {
            Image(systemName: "chevron.right")
                .font(.system(size: 12, weight: .bold))
                .foregroundStyle(Theme.orange)
                .accessibilityHidden(true)
            TextField("", text: $draft, prompt: Text("Command  ·  try \"help\"").foregroundStyle(Theme.textSecondary))
                .textFieldStyle(.plain)
                .font(.system(size: 14, design: .monospaced))
                .focused($focused)
                .onSubmit(send)
                .accessibilityLabel("Command")
                .accessibilityHint("Type a command and press Return. Try help.")
                .accessibilityIdentifier("dashboard.command")
            if assistant.isWorking {
                ProgressView().controlSize(.small)
                    .accessibilityLabel("Working")
            }
            CaptureButtons(assistant: assistant)
            Text(shortcut.current.displayString)
                .font(Theme.Font.label)
                .foregroundStyle(Theme.textSecondary)
                .accessibilityLabel("Shortcut: \(shortcut.current.spokenString)")
        }
        .padding(.horizontal, Theme.Space.xl)
        .padding(.vertical, Theme.Space.l)
        .onAppear { focused = true }
    }

    private func send() {
        let text = draft
        draft = ""
        let before = assistant.latest?.id
        Task {
            await assistant.submit(text)
            // VoiceOver users can't see the reply appear, so read it out.
            if let latest = assistant.latest, latest.id != before {
                AccessibilityNotification.Announcement(latest.reply).post()
            }
        }
    }
}
