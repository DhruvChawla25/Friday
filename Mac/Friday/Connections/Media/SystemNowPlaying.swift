// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// macOS's own Now Playing (what the Control Center media tile shows), for
/// any app: every browser and Chrome profile, Apple Music, Podcasts, TV, VLC,
/// Spotify. Read locally; no internet, no permission prompt.
///
/// Since macOS 15.4 MediaRemote only answers Apple-signed processes, so this
/// runs the system's /usr/bin/perl with Friday's bundled
/// libFridayNowPlaying.dylib (FridayNowPlaying/FridayNowPlaying.m), which
/// prints one JSON line and exits. Titles stay in memory, never saved or logged.
enum SystemNowPlaying {
    struct Snapshot: Equatable, Sendable {
        var title: String
        var artist: String?
        var album: String?
        var isPlaying: Bool
        /// The app that is playing, e.g. "com.google.Chrome" or "com.apple.Music".
        var bundleID: String?
        var duration: Double?
        var elapsed: Double?
    }

    /// MRMediaRemoteSendCommand numbers. The helper accepts only these.
    enum Command: Int, Sendable {
        case togglePlayPause = 2
        case next = 4
        case previous = 5
    }

    static var helperURL: URL? {
        let url = Bundle.main.privateFrameworksURL?.appendingPathComponent("libFridayNowPlaying.dylib")
        return url.flatMap { FileManager.default.fileExists(atPath: $0.path) ? $0 : nil }
    }

    /// What is playing system-wide, or nil when nothing is (or the helper is missing).
    static func read() async -> Snapshot? {
        guard let output = await runHelper(mode: "get") else {
            Log.connections.notice("Now Playing helper did not run")
            return nil
        }
        // Whether it answered, never what is playing.
        Log.connections.debug("Now Playing helper answered: \(output.hasPrefix("{\"") ? "item" : "empty")")
        return parse(output)
    }

    @discardableResult
    static func send(_ command: Command) async -> Bool {
        await runHelper(mode: "send:\(command.rawValue)")?.trimmingCharacters(in: .whitespacesAndNewlines) == "ok"
    }

    static func parse(_ output: String) -> Snapshot? {
        guard let line = output.split(separator: "\n").first, let data = line.data(using: .utf8),
            let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
            let title = (object["title"] as? String)?.trimmingCharacters(in: .whitespaces), !title.isEmpty
        else { return nil }
        func string(_ key: String) -> String? {
            guard let value = object[key] as? String, !value.isEmpty else { return nil }
            return value
        }
        let rate = (object["rate"] as? NSNumber)?.doubleValue
        let playing = (object["playing"] as? NSNumber)?.boolValue ?? ((rate ?? 0) > 0)
        return Snapshot(
            title: title, artist: string("artist"), album: string("album"), isPlaying: playing,
            bundleID: string("parent") ?? string("bundle"),
            duration: (object["duration"] as? NSNumber)?.doubleValue,
            elapsed: (object["elapsed"] as? NSNumber)?.doubleValue)
    }

    /// The perl one-liner: load the helper and call its single entry point.
    static let loader =
        "use DynaLoader; my $l = DynaLoader::dl_load_file($ARGV[0], 0) or exit 1; "
        + "my $s = DynaLoader::dl_find_symbol($l, 'friday_now_playing') or exit 1; "
        + "DynaLoader::dl_install_xsub('main::run', $s); run();"

    private static func runHelper(mode: String) async -> String? {
        guard let helper = helperURL else { return nil }
        return await Task.detached(priority: .userInitiated) { () -> String? in
            let process = Process()
            process.executableURL = URL(fileURLWithPath: "/usr/bin/perl")
            process.arguments = ["-e", loader, helper.path]
            process.environment = ["FRIDAY_NOW_PLAYING": mode, "PATH": "/usr/bin:/bin"]
            let pipe = Pipe()
            process.standardOutput = pipe
            process.standardError = FileHandle.nullDevice
            do { try process.run() } catch { return nil }
            // The helper gives up after 2 s itself; this is a backstop for a hang.
            let deadline = DispatchTime.now() + .seconds(4)
            DispatchQueue.global().asyncAfter(deadline: deadline) { [process] in
                if process.isRunning { process.terminate() }
            }
            let data = pipe.fileHandleForReading.readDataToEndOfFile()
            process.waitUntilExit()
            return String(data: data, encoding: .utf8)
        }.value
    }
}
