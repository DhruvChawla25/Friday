// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import AppIntents
import AppKit

/// Connects App Intents to the running Friday. Intents send the same
/// commands you would type, so Shortcuts, Spotlight and the dashboard
/// always agree, and each run shows up in the dashboard's log.
@MainActor
enum IntentBridge {
    /// Runs a command and returns Friday's reply. Replaced in tests.
    static var run: @MainActor (String) async -> String = { text in
        guard let app = NSApp.delegate as? AppDelegate else { return "Friday is not ready yet." }
        return await app.assistant.submit(text) ?? "Friday is busy. Try again in a moment."
    }

    /// Shows the dashboard. Replaced in tests.
    static var showDashboard: @MainActor () -> Void = {
        (NSApp.delegate as? AppDelegate)?.showDashboard()
    }

    /// The command an intent sends for an app name, or nil if the name is blank.
    static func closeCommand(for app: String) -> String? {
        let name = app.trimmingCharacters(in: .whitespacesAndNewlines)
        return name.isEmpty ? nil : "close \(name)"
    }
}

struct OpenDashboardIntent: AppIntent {
    static let title: LocalizedStringResource = "Open Friday Dashboard"
    static let description = IntentDescription("Shows Friday's dashboard.")

    @MainActor
    func perform() async throws -> some IntentResult {
        IntentBridge.showDashboard()
        return .result()
    }
}

struct WhatsRunningIntent: AppIntent {
    static let title: LocalizedStringResource = "What's Running"
    static let description = IntentDescription("Lists the apps open on this Mac.")

    @MainActor
    func perform() async throws -> some IntentResult & ReturnsValue<String> & ProvidesDialog {
        let reply = await IntentBridge.run("what's running")
        return .result(value: reply, dialog: "\(reply)")
    }
}

struct CloseAppIntent: AppIntent {
    static let title: LocalizedStringResource = "Close App"
    static let description = IntentDescription("Quits an open app the polite way, as if you chose Quit.")

    @Parameter(title: "App", requestValueDialog: "Which app should I close?")
    var app: String

    static var parameterSummary: some ParameterSummary {
        Summary("Close \(\.$app)")
    }

    @MainActor
    func perform() async throws -> some IntentResult & ReturnsValue<String> & ProvidesDialog {
        guard let command = IntentBridge.closeCommand(for: app) else {
            throw $app.needsValueError("Which app should I close?")
        }
        let reply = await IntentBridge.run(command)
        return .result(value: reply, dialog: "\(reply)")
    }
}

struct CheckWhatsAppIntent: AppIntent {
    static let title: LocalizedStringResource = "Check WhatsApp"
    static let description = IntentDescription(
        "Counts unread WhatsApp chats from WhatsApp's own data on this Mac. Never reads messages.")

    @MainActor
    func perform() async throws -> some IntentResult & ReturnsValue<String> & ProvidesDialog {
        let reply = await IntentBridge.run("check whatsapp")
        return .result(value: reply, dialog: "\(reply)")
    }
}

/// Ready-made shortcuts with natural phrases, shown in Shortcuts and Spotlight.
struct FridayShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(
            intent: OpenDashboardIntent(),
            phrases: ["Open \(.applicationName)", "Show the \(.applicationName) dashboard"],
            shortTitle: "Open Dashboard", systemImageName: "rectangle.on.rectangle")
        AppShortcut(
            intent: WhatsRunningIntent(),
            phrases: ["What's running in \(.applicationName)", "Ask \(.applicationName) what's running"],
            shortTitle: "What's Running", systemImageName: "square.stack.3d.up")
        AppShortcut(
            intent: CloseAppIntent(),
            phrases: ["Close an app with \(.applicationName)", "Ask \(.applicationName) to close an app"],
            shortTitle: "Close App", systemImageName: "xmark.app")
        AppShortcut(
            intent: CheckWhatsAppIntent(),
            phrases: ["Check WhatsApp with \(.applicationName)", "Ask \(.applicationName) who messaged me"],
            shortTitle: "Check WhatsApp", systemImageName: "message")
    }
}
