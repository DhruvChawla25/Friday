// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import AppKit

enum LaunchResult: Sendable, Equatable {
    case launched(String)
    case notFound
    case failed(String)
}

protocol AppLaunching: Sendable {
    @MainActor func launchApp(named name: String) async -> LaunchResult
}

/// Opens installed Mac apps: "open WhatsApp", "launch Chrome".
struct OpenAppSkill: Skill {
    let name = "Open app"
    let example = "open Calendar"

    /// Apps Friday will never open, by user decision.
    static let blockedApps: Set<String> = ["instagram"]

    let launcher: any AppLaunching
    /// Opens Terminal, with this AI tool in it if there is one. Core's reply, or nil when Core is off.
    var terminal: @Sendable (_ tool: String?) async -> String? = { tool in
        await Brain.live.act("open_terminal", tool.map { ["tool": .text($0)] } ?? [:])
    }

    func canHandle(_ command: Command) -> Bool { OpenRequest.parse(command) != nil }

    func handle(_ command: Command) async -> String {
        await open(command) ?? notFound(command)
    }

    /// Nil when there is no such app.
    func open(_ command: Command) async -> String? {
        switch OpenRequest.parse(command) {
        case nil: return nil
        case .tool(let id)?:
            return await terminal(id)
                ?? String(localized: "Friday Core did not answer. It has to be running to open that in Terminal.")
        case .terminalWindow?:
            if let reply = await terminal(nil) { return reply }
            return await launch(["Terminal"])
        case .app(let names)?: return await launch(names)
        }
    }

    func notFound(_ command: Command) -> String {
        guard case .app(let names)? = OpenRequest.parse(command), let name = names.last else {
            return "Specify an app to open."
        }
        if OpenRequest.isModel(name) {
            return String(
                localized: "\(name) is an AI model, not an app. Say \"open OpenCode\" to use it there.",
                comment: "The name of a language model, e.g. Qwen")
        }
        return "No app named \"\(name)\" is installed."
    }

    private func launch(_ names: [String]) async -> String? {
        if let name = names.first, Self.blockedApps.contains(where: { name.lowercased().contains($0) }) {
            return Persona.blocked(names.last ?? name)
        }
        for name in names {
            switch await launcher.launchApp(named: name) {
            case .launched(let opened): return "Opened \(opened)."
            case .notFound: continue
            case .failed(let reason): return "Could not open \(name): \(reason)"
            }
        }
        return nil
    }
}

/// Finds apps by bundle identifier (common aliases) or by name in the
/// standard Applications folders, then opens them with NSWorkspace.
struct WorkspaceAppLauncher: AppLaunching {
    static let aliases: [String: String] = [
        "chrome": "com.google.Chrome",
        "google chrome": "com.google.Chrome",
        "whatsapp": "net.whatsapp.WhatsApp",
        "claude": "com.anthropic.claudefordesktop",
        "mail": "com.apple.mail",
        "calendar": "com.apple.iCal",
        "safari": "com.apple.Safari",
        "notes": "com.apple.Notes",
        "reminders": "com.apple.reminders",
        "terminal": "com.apple.Terminal",
        "finder": "com.apple.finder",
        "settings": "com.apple.systempreferences",
        "system settings": "com.apple.systempreferences",
        "xcode": "com.apple.dt.Xcode",
        "vs code": "com.microsoft.VSCode",
        "vscode": "com.microsoft.VSCode",
    ]

    static let searchDirectories: [URL] =
        [
            "/Applications", "/Applications/Utilities",
            "/System/Applications", "/System/Applications/Utilities",
        ].map { URL(filePath: $0, directoryHint: .isDirectory) }
        + FileManager.default.urls(for: .applicationDirectory, in: .userDomainMask)

    @MainActor
    func launchApp(named name: String) async -> LaunchResult {
        guard let url = locate(name) else { return .notFound }
        let configuration = NSWorkspace.OpenConfiguration()
        configuration.activates = true
        do {
            try await NSWorkspace.shared.openApplication(at: url, configuration: configuration)
            return .launched(url.deletingPathExtension().lastPathComponent)
        } catch {
            return .failed(error.localizedDescription)
        }
    }

    @MainActor
    private func locate(_ name: String) -> URL? {
        let query = name.lowercased()
        if let bundleID = Self.aliases[query],
            let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: bundleID)
        {
            return url
        }
        return Self.find(query, in: Self.searchDirectories)
    }

    /// Exact name match first, then the shortest name with a word that starts
    /// with the query: "code" is Visual Studio Code, never Xcode.
    static func find(_ query: String, in directories: [URL]) -> URL? {
        let apps = directories.flatMap { directory in
            (try? FileManager.default.contentsOfDirectory(at: directory, includingPropertiesForKeys: nil))?
                .filter { $0.pathExtension == "app" } ?? []
        }
        func appName(_ url: URL) -> String { url.deletingPathExtension().lastPathComponent.lowercased() }
        if let exact = apps.first(where: { appName($0) == query }) { return exact }
        return
            apps
            .filter { " \(appName($0))".contains(" \(query)") }
            .min { appName($0).count < appName($1).count }
    }
}
