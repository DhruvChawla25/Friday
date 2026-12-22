// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// Answers "what can I install" / "list dmgs" by listing disk images in Downloads,
/// and hands "install Notion" to Core, which checks the disk image and then asks
/// for your approval in the dashboard. Nothing is installed from here.
struct InstallSkill: Skill {
    let name = "Install"
    let example = "what can I install"

    /// Folder to scan. Defaults to the real Downloads folder (needs the Downloads read entitlement).
    var downloads: @Sendable () -> URL? = {
        FileManager.default.urls(for: .downloadsDirectory, in: .userDomainMask).first
    }

    /// Nil when Core is off.
    var install: @Sendable (_ app: String) async -> String? = {
        await Brain.live.act("install_app", ["app": .text($0)])
    }

    func canHandle(_ command: Command) -> Bool {
        Self.listsDMGs(command) || Self.app(in: command) != nil
    }

    private static func listsDMGs(_ command: Command) -> Bool {
        let text = command.normalized
        return text.contains("what can i install") || text.contains("what could i install")
            || text == "list dmgs" || text == "list dmg" || text == "list dmg files"
            || text == "show dmgs" || text == "show dmg files"
    }

    /// The app in "install Notion". Nil for longer requests such as "install
    /// ffmpeg with homebrew" or "install updates", which are not about a disk image.
    static func app(in command: Command) -> String? {
        guard command.normalized.hasPrefix("install "), let app = command.argument(after: "install ") else {
            return nil
        }
        if app.lowercased().hasSuffix(".dmg") { return app }
        let words = Command(app).words
        let other: Set<String> = [
            "with", "via", "using", "on", "in", "from", "for", "and", "to", "it", "this", "that", "update", "updates",
            "dependencies", "package", "packages", "homebrew", "brew", "npm", "pip",
        ]
        return (1...5).contains(words.count) && other.isDisjoint(with: words) ? app : nil
    }

    func handle(_ command: Command) async -> String {
        if let app = Self.app(in: command) {
            return await install(app)
                ?? String(localized: "Friday Core did not answer. It has to be running to install an app.")
        }
        guard let folder = downloads() else { return "I cannot find your Downloads folder." }
        return Self.reply(for: Self.listDMGs(in: folder))
    }

    struct Entry: Equatable {
        let name: String
        let size: Int64
        let modified: Date
    }

    /// Lists `*.dmg` files directly inside `folder`, newest first.
    static func listDMGs(in folder: URL) -> [Entry] {
        let keys: [URLResourceKey] = [.fileSizeKey, .contentModificationDateKey, .isRegularFileKey]
        let urls =
            (try? FileManager.default.contentsOfDirectory(
                at: folder, includingPropertiesForKeys: keys, options: [.skipsHiddenFiles])) ?? []
        return
            urls
            .filter { $0.pathExtension.lowercased() == "dmg" }
            .compactMap { url -> Entry? in
                guard let values = try? url.resourceValues(forKeys: Set(keys)),
                    values.isRegularFile == true
                else { return nil }
                return Entry(
                    name: url.lastPathComponent,
                    size: Int64(values.fileSize ?? 0),
                    modified: values.contentModificationDate ?? .distantPast)
            }
            .sorted { $0.modified > $1.modified }
    }

    static func reply(for entries: [Entry]) -> String {
        guard !entries.isEmpty else { return "There are no DMG files in your Downloads folder." }
        let noun = entries.count == 1 ? "1 DMG" : "\(entries.count) DMGs"
        let lines = entries.map { "\($0.name) (\(formatted(size: $0.size)))" }
        return "You can install from \(noun) in Downloads, newest first:\n" + lines.joined(separator: "\n")
    }

    static func formatted(size: Int64) -> String {
        ByteCountFormatter.string(fromByteCount: size, countStyle: .file)
    }
}
