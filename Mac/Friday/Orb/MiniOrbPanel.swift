// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import AppKit
import SwiftUI

/// The small orb in the centre of the screen while you talk with Friday.
/// It never takes focus from the app you are using.
@MainActor
final class MiniOrbPanel: ConversationController.Stage {
    private static let size = CGSize(width: 420, height: 230)
    private static let fade: TimeInterval = 0.18
    private var panel: NSPanel?

    func show(_ controller: ConversationController) {
        let panel = panel ?? makePanel(controller)
        self.panel = panel
        // The screen you are working on is the one with the pointer.
        let screen = NSScreen.screens.first { $0.frame.contains(NSEvent.mouseLocation) } ?? .main
        if let frame = screen?.visibleFrame {
            panel.setFrameOrigin(CGPoint(x: frame.midX - Self.size.width / 2, y: frame.midY - Self.size.height / 2))
        }
        panel.alphaValue = 0
        panel.orderFrontRegardless()
        NSAnimationContext.runAnimationGroup { context in
            context.duration = Self.fade
            panel.animator().alphaValue = 1
        }
    }

    func hide() {
        guard let panel else { return }
        // A new panel each time, so a conversation reopened mid-fade is not hidden by the old one.
        self.panel = nil
        NSAnimationContext.runAnimationGroup { context in
            context.duration = Self.fade
            panel.animator().alphaValue = 0
        } completionHandler: {
            MainActor.assumeIsolated { panel.orderOut(nil) }
        }
    }

    private func makePanel(_ controller: ConversationController) -> NSPanel {
        let panel = NSPanel(
            contentRect: CGRect(origin: .zero, size: Self.size), styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered, defer: false)
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = false
        panel.level = .statusBar
        panel.hidesOnDeactivate = false
        panel.isReleasedWhenClosed = false
        panel.becomesKeyOnlyIfNeeded = true
        // Unlike the corner orb, you asked for this one: show it over full-screen apps too.
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
        panel.contentView = NSHostingView(rootView: MiniOrbView(controller: controller))
        return panel
    }
}

private struct MiniOrbView: View {
    let controller: ConversationController
    private static let diameter: CGFloat = 96

    var body: some View {
        VStack(spacing: Theme.Space.m) {
            Button(action: controller.toggle) { orb }
                .buttonStyle(.plain)
                .accessibilityLabel("Friday, \(status)")
                .accessibilityHint("Ends the conversation")
            VStack(spacing: 4) {
                SectionLabel(text: status)
                if !controller.conversation.caption.isEmpty {
                    Text(controller.conversation.caption)
                        .font(.system(size: 13))
                        .foregroundStyle(Theme.textPrimary)
                        .multilineTextAlignment(.center)
                        // The newest words matter most.
                        .lineLimit(3)
                        .truncationMode(.head)
                }
            }
            .padding(.horizontal, Theme.Space.l)
            .padding(.vertical, Theme.Space.s)
            .background(
                RoundedRectangle(cornerRadius: Theme.corner, style: .continuous).fill(Theme.ink.opacity(0.88)))
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .padding(Theme.Space.m)
        .environment(\.colorScheme, .dark)
    }

    private var orb: some View {
        ZStack {
            Circle().fill(Theme.ink.opacity(0.94))
                .shadow(color: Theme.orange.opacity(isListening ? 0.7 : 0.35), radius: isListening ? 14 : 8)
            Circle().strokeBorder(
                isListening ? Theme.amber : Theme.orange.opacity(0.45), lineWidth: isListening ? 2 : 1)
            RibbonView(segments: 56, period: isListening ? 9 : 4, showsOrbits: true, showsStars: false)
                .padding(10)
                .accessibilityHidden(true)
        }
        .frame(width: Self.diameter, height: Self.diameter)
        .contentShape(Circle())
        .animation(.easeOut(duration: 0.2), value: isListening)
    }

    private var isListening: Bool { controller.conversation.phase == .listening }

    private var status: String {
        switch controller.conversation.phase {
        case .off: "Off"
        case .listening: "Listening"
        case .thinking: "Working"
        case .speaking: "Speaking"
        }
    }
}
