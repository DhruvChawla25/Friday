// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// Decides whether the welcome opens by itself: once, on a fresh install, and
/// never for someone who already used Friday before the welcome existed.
@MainActor
struct FirstRun {
    static let shownKey = "welcomeShown"

    /// The sandbox container is made in the first seconds of the first launch.
    /// Older than this at launch means Friday has run here before.
    static let freshWindow: TimeInterval = 5 * 60

    /// Settings only a person changes, so any of them means Friday was in use.
    private static let settingsKeys = [
        MemoryStore.enabledKey, Connections.showNamesKey, TalkKeyWatcher.enabledKey, Speaker.enabledKey,
        Speaker.voiceKey, Speaker.rateKey, SpokenLanguage.key, HotKeyShortcut.defaultsKey, OrbPositionStore.defaultsKey,
    ]

    private let defaults: UserDefaults
    private let memoryFile: URL
    private let containerCreated: Date?
    private let now: Date

    init(
        defaults: UserDefaults = .standard, memoryFile: URL = MemoryStore.standard.fileURL,
        containerCreated: Date? = FirstRun.containerCreationDate(), now: Date = .now
    ) {
        self.defaults = defaults
        self.memoryFile = memoryFile
        self.containerCreated = containerCreated
        self.now = now
    }

    var shouldShowWelcome: Bool { !defaults.bool(forKey: Self.shownKey) && !hasBeenUsed }

    /// Recorded when the welcome opens, not when it is finished: closing it
    /// halfway is an answer too, and it must not come back.
    func markShown() { defaults.set(true, forKey: Self.shownKey) }

    private var hasBeenUsed: Bool {
        if let containerCreated, now.timeIntervalSince(containerCreated) > Self.freshWindow { return true }
        if FileManager.default.fileExists(atPath: memoryFile.path) { return true }
        return Self.settingsKeys.contains { defaults.object(forKey: $0) != nil }
    }

    /// Nil outside the sandbox, where the home folder says nothing about Friday.
    static func containerCreationDate() -> Date? {
        guard ProcessInfo.processInfo.environment["APP_SANDBOX_CONTAINER_ID"] != nil else { return nil }
        return try? URL(filePath: NSHomeDirectory()).resourceValues(forKeys: [.creationDateKey]).creationDate
    }
}
