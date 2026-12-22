// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import AppKit

/// Everything the WhatsApp connection asks of this Mac, so tests can run it
/// without opening WhatsApp's data, Chrome or any window.
@MainActor
struct WhatsAppSystem {
    var isInstalled: () -> Bool
    /// Opens WhatsApp's database read-only. Runs off the main actor.
    var read: @Sendable (_ names: Bool) async -> Result<WhatsAppDatabase.Report, WhatsAppDatabase.Failure>
    /// The WhatsApp Web tab in Chrome, from its title only.
    var readWeb: () -> WhatsAppWebFallback.State
    var isChromeInstalled: () -> Bool
    var openWhatsApp: () -> Void
    var openWhatsAppWeb: () -> Void
    /// Asks macOS once for permission to read Chrome's tab titles.
    var askForChrome: () async -> ChromeTabs.Access
    var openSettings: (PrivacySettings) -> Void
    var showsNames: () -> Bool
    var now: () -> Date

    static let bundleID = "net.whatsapp.WhatsApp"

    static var live: WhatsAppSystem {
        WhatsAppSystem(
            isInstalled: { NSWorkspace.shared.urlForApplication(withBundleIdentifier: bundleID) != nil },
            read: { names in
                await Task.detached(priority: .utility) {
                    WhatsAppDatabase.read(home: AIUsageMonitor.realHome, readsNames: names)
                }.value
            },
            readWeb: {
                let access = ChromeTabs.isRunning ? ChromeTabs.access(askIfNeeded: false) : .chromeNotRunning
                return WhatsAppWebFallback.state(
                    chromeInstalled: ChromeTabs.isInstalled, access: access,
                    titles: access == .granted ? ChromeTabs.titles() : nil)
            },
            isChromeInstalled: { ChromeTabs.isInstalled },
            openWhatsApp: {
                guard let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: bundleID) else { return }
                NSWorkspace.shared.openApplication(at: url, configuration: NSWorkspace.OpenConfiguration())
            },
            openWhatsAppWeb: { ChromeTabs.openWhatsAppWeb() },
            askForChrome: { await Task.detached { ChromeTabs.access(askIfNeeded: true) }.value },
            openSettings: { $0.open() },
            showsNames: { UserDefaults.standard.object(forKey: Connections.showNamesKey) as? Bool ?? true },
            now: { .now })
    }
}
