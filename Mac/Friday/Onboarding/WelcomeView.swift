// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import SwiftUI

/// The first-run welcome: what Friday is, what stays private, and connecting apps.
struct WelcomeView: View {
    let model: WelcomeModel
    let shortcut: HotKeyShortcut
    let readsWhatsApp: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @AccessibilityFocusState private var titleFocused: Bool

    var body: some View {
        VStack(spacing: 0) {
            ScrollView {
                WelcomePageView(
                    page: model.page, model: model, shortcut: shortcut, readsWhatsApp: readsWhatsApp,
                    titleFocused: $titleFocused
                )
                .id(model.page)
                .transition(.opacity)
            }
            .scrollBounceBehavior(.basedOnSize)
            Rectangle().fill(Theme.hairline).frame(height: 1)
            footer
        }
        .background(Theme.backgroundGradient.ignoresSafeArea())
        .foregroundStyle(Theme.textPrimary)
        .animation(reduceMotion ? nil : .easeOut(duration: 0.2), value: model.page)
        // VoiceOver starts each page at its title instead of staying on the button.
        .onChange(of: model.page) { titleFocused = true }
    }

    private var footer: some View {
        HStack(spacing: Theme.Space.m) {
            Text(model.page.step).scaledFont(11, design: .monospaced).foregroundStyle(Theme.textSecondary)
            Spacer(minLength: 0)
            if model.page.previous != nil {
                Button("Back") { model.goBack() }
                    .buttonStyle(WelcomeButtonStyle(isProminent: false))
                    .keyboardShortcut("[")
            }
            Button(model.page.next == nil ? "Done" : "Continue") { model.advance() }
                .buttonStyle(WelcomeButtonStyle())
                .keyboardShortcut(.defaultAction)
        }
        .padding(.horizontal, Theme.Space.xl)
        .padding(.vertical, Theme.Space.l)
    }
}

/// One page's content. Separate from the scroll view so it can be drawn on its own.
struct WelcomePageView: View {
    let page: WelcomePage
    let model: WelcomeModel
    let shortcut: HotKeyShortcut
    let readsWhatsApp: Bool
    let titleFocused: AccessibilityFocusState<Bool>.Binding

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.l) {
            if page == .about {
                RibbonView(showsStars: false)
                    .frame(width: 120, height: 120)
                    .frame(maxWidth: .infinity)
                    .accessibilityHidden(true)
            }
            Text(page.title)
                .scaledFont(22, weight: .semibold, design: .monospaced)
                .accessibilityAddTraits(.isHeader)
                .accessibilityFocused(titleFocused)
            switch page {
            case .about: about
            case .privacy: privacy
            case .connect: connect
            }
        }
        .fixedSize(horizontal: false, vertical: true)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(Theme.Space.xl)
    }

    @ViewBuilder private var about: some View {
        lead("A quiet assistant that lives on your Mac, does what you tell it, and shows what needs your attention.")
        WelcomePoint(
            symbol: "keyboard", title: "Type",
            text: "Press \(shortcut.displayString) or click the orb, then type a command such as \"open Safari\".",
            spoken: "Press \(shortcut.spokenString) or click the orb, then type a command such as \"open Safari\".")
        WelcomePoint(
            symbol: "waveform", title: "Talk",
            text: "Double-tap Right Option and speak. Press it once, or say \"goodbye\", to stop.")
        WelcomePoint(
            symbol: "circle.hexagongrid.fill", title: "Glance",
            text:
                "The orb counts your unread chats. The dashboard adds today's events, what is playing and your AI limits."
        )
    }

    @ViewBuilder private var privacy: some View {
        WelcomePoint(
            symbol: "network.slash", title: "The app cannot go online",
            text:
                "macOS blocks the Friday app from the internet. No account, no tracking. Apps it opens, such as your browser, go online as usual."
        )
        WelcomePoint(
            symbol: "eye.slash", title: "It takes only what it shows",
            text:
                "From WhatsApp, chat names and unread numbers, never message text. From your AI tools' files, only usage numbers. The app never sends a message."
        )
        WelcomePoint(
            symbol: "internaldrive", title: "Voice and memory stay here",
            text:
                "Speech becomes text on this Mac, and audio is never saved. Memory is off until you turn it on, in one text file you can edit or wipe."
        )
        VStack(alignment: .leading, spacing: Theme.Space.s) {
            Label("Friday Core is different", systemImage: "exclamationmark.shield")
                .scaledFont(13, weight: .semibold)
                .foregroundStyle(Theme.amber)
                .accessibilityAddTraits(.isHeader)
            Text(
                "Core is an optional second part, off until you install it. It runs outside the sandbox with your access to this Mac. Commands the app does not know go to a model on this Mac."
            )
            Text(
                "Core can also start AI agents, such as Claude Code or Gemini CLI. A cloud agent sends your request and the files it reads to its own company. Agents can go online, change files and run commands, and Friday does not fence them in yet."
            )
        }
        .scaledFont(12)
        .fixedSize(horizontal: false, vertical: true)
        .padding(Theme.Space.m)
        .frame(maxWidth: .infinity, alignment: .leading)
        .welcomeCard(border: Theme.orange.opacity(0.4))
    }

    @ViewBuilder private var connect: some View {
        lead("All optional. macOS asks you to confirm each one, and you can change your mind in System Settings.")
        VStack(spacing: Theme.Space.s) {
            ForEach(model.rows) { PermissionRow(row: $0, model: model) }
        }
        if readsWhatsApp {
            Text(
                "Friday also reads chat names and unread numbers from WhatsApp for Mac's own data. If macOS asks about data from other apps, that is why. If you refuse, only the count is missing."
            )
            .scaledFont(11)
            .foregroundStyle(Theme.textSecondary)
        }
    }

    private func lead(_ text: LocalizedStringKey) -> some View {
        Text(text).scaledFont(13).foregroundStyle(Theme.textPrimary)
    }
}

private struct WelcomePoint: View {
    let symbol: String
    let title: LocalizedStringKey
    let text: LocalizedStringKey
    /// For VoiceOver, when the text has symbols it would misread.
    var spoken: LocalizedStringKey?

    var body: some View {
        HStack(alignment: .top, spacing: Theme.Space.m) {
            WelcomeIcon(symbol: symbol)
            VStack(alignment: .leading, spacing: Theme.Space.xs) {
                Text(title).scaledFont(13, weight: .semibold)
                Text(text)
                    .scaledFont(12)
                    .foregroundStyle(Theme.textPrimary.opacity(0.8))
                    .accessibilityLabel(Text(spoken ?? text))
            }
        }
        .accessibilityElement(children: .combine)
    }
}

private struct PermissionRow: View {
    let row: WelcomeModel.Row
    let model: WelcomeModel

    var body: some View {
        HStack(alignment: .top, spacing: Theme.Space.m) {
            WelcomeIcon(symbol: row.permission.symbol)
            VStack(alignment: .leading, spacing: Theme.Space.s) {
                VStack(alignment: .leading, spacing: Theme.Space.xs) {
                    Text(row.permission.name).scaledFont(13, weight: .semibold)
                    Text(row.permission.reason).scaledFont(12).foregroundStyle(Theme.textPrimary.opacity(0.8))
                    if let note = row.note {
                        Text(note).scaledFont(11)
                            .foregroundStyle(row.state == .allowed ? Theme.online : Theme.textSecondary)
                    }
                }
                .accessibilityElement(children: .combine)
                if let action = row.action {
                    HStack(spacing: Theme.Space.s) {
                        Button(action == .ask ? "Allow…" : "Open Settings") {
                            Task { await model.act(on: row.permission) }
                        }
                        .buttonStyle(WelcomeButtonStyle(isSmall: true))
                        .accessibilityLabel(
                            action == .ask
                                ? Text("Allow \(row.permission.name)")
                                : Text("Open System Settings for \(row.permission.name)"))
                        Button("Not now") { model.skip(row.permission) }
                            .buttonStyle(WelcomeButtonStyle(isProminent: false, isSmall: true))
                            .accessibilityLabel(Text("Not now, \(row.permission.name)"))
                    }
                }
            }
            Spacer(minLength: 0)
        }
        .padding(Theme.Space.m)
        .welcomeCard(border: row.state == .allowed ? Theme.online.opacity(0.35) : Theme.hairline)
        // The buttons vanish after an answer, so say what happened.
        .onChange(of: row.note) { _, note in
            guard let note else { return }
            AccessibilityNotification.Announcement("\(row.permission.name). \(note)").post()
        }
    }
}

private struct WelcomeIcon: View {
    let symbol: String
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        Image(systemName: symbol)
            .scaledFont(15, weight: .medium)
            .foregroundStyle(Theme.orange)
            .frame(width: 28 * textSize.welcomeScale)
            .accessibilityHidden(true)
    }
}

private struct WelcomeButtonStyle: ButtonStyle {
    var isProminent = true
    var isSmall = false

    func makeBody(configuration: Configuration) -> some View {
        Label(configuration: configuration, isProminent: isProminent, isSmall: isSmall)
    }

    /// A view of its own, because only a view can see keyboard focus.
    private struct Label: View {
        let configuration: Configuration
        let isProminent: Bool
        let isSmall: Bool
        @Environment(\.isFocused) private var isFocused

        var body: some View {
            configuration.label
                .scaledFont(isSmall ? 11 : 13, weight: .semibold)
                .foregroundStyle(isProminent ? Theme.ink : Theme.textPrimary)
                .padding(.horizontal, isSmall ? 10 : 16)
                .padding(.vertical, isSmall ? 4 : 7)
                .background(Capsule().fill(isProminent ? Theme.orange : Color.white.opacity(0.1)))
                .opacity(configuration.isPressed ? 0.7 : 1)
                .overlay {
                    if isFocused { Capsule().strokeBorder(Theme.textPrimary, lineWidth: 2).padding(-3) }
                }
                .contentShape(Capsule())
        }
    }
}

extension DynamicTypeSize {
    /// By hand, because macOS does not grow fonts or `@ScaledMetric` with this setting.
    fileprivate var welcomeScale: CGFloat {
        switch self {
        case .xSmall, .small, .medium, .large: 1
        case .xLarge: 1.1
        case .xxLarge: 1.2
        case .xxxLarge: 1.35
        case .accessibility1: 1.5
        case .accessibility2: 1.7
        default: 2
        }
    }
}

/// Theme's sizes, grown with the reader's text size.
private struct ScaledFont: ViewModifier {
    @Environment(\.dynamicTypeSize) private var textSize
    let size: CGFloat
    let weight: Font.Weight
    let design: Font.Design

    func body(content: Content) -> some View {
        content.font(.system(size: size * textSize.welcomeScale, weight: weight, design: design))
    }
}

extension View {
    fileprivate func scaledFont(
        _ size: CGFloat, weight: Font.Weight = .regular, design: Font.Design = .default
    ) -> some View {
        modifier(ScaledFont(size: size, weight: weight, design: design))
    }

    fileprivate func welcomeCard(border: Color) -> some View {
        background(
            RoundedRectangle(cornerRadius: Theme.corner, style: .continuous).fill(Color.white.opacity(0.035))
        )
        .overlay(RoundedRectangle(cornerRadius: Theme.corner, style: .continuous).strokeBorder(border, lineWidth: 1))
    }
}
