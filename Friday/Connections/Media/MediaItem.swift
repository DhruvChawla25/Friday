// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// Something playing (or paused) right now. In memory only: never saved,
/// logged or added to Friday's memory.
struct MediaItem: Identifiable, Equatable, Sendable {
    enum Source: Equatable, Sendable {
        case spotify, youtube, youtubeMusic
        /// Any other app macOS reports as playing, by its display name.
        case app(String)

        var label: String {
            switch self {
            case .spotify: "Spotify"
            case .youtube: "YouTube"
            case .youtubeMusic: "YouTube Music"
            case .app(let name): name
            }
        }
    }

    enum State: Equatable, Sendable { case playing, paused, unknown }

    enum Control: Equatable, Sendable { case playPause, next, previous, reveal }

    /// "spotify", "system", or "<browser bundle id>:<window id>:<tab id>".
    var id: String
    var source: Source
    var title: String
    var subtitle: String?
    var state: State
    var controls: Set<Control>

    /// The app it plays in: icon and "show".
    var bundleID: String = MediaApp.spotify.bundleID
    /// Browser window and tab, for YouTube tab items.
    var browser: MediaApp?
    var chromeWindowID: Int?
    var chromeTabID: Int?
    /// Play/pause/next/previous go through macOS Now Playing (MediaRemote)
    /// instead of AppleScript: for apps Friday has no script for, and for
    /// the playing YouTube tab when the browser's JavaScript is off.
    var usesSystemControls = false
}

/// The apps Friday can ask what is playing over Apple Events.
enum MediaApp: Equatable, Hashable, Sendable, CaseIterable {
    case spotify, chrome, brave

    /// Browsers with Chrome's AppleScript dictionary (every profile's windows).
    static let browsers: [MediaApp] = [.chrome, .brave]

    var bundleID: String {
        switch self {
        case .spotify: "com.spotify.client"
        case .chrome: "com.google.Chrome"
        case .brave: "com.brave.Browser"
        }
    }

    var name: String {
        switch self {
        case .spotify: "Spotify"
        case .chrome: "Chrome"
        case .brave: "Brave"
        }
    }

    /// A harmless real read, run by Connect to bring up macOS's permission prompt.
    var consentScript: String {
        let command = self == .spotify ? "get player state" : "count windows"
        return """
            with timeout of 120 seconds
                tell application id "\(bundleID)" to \(command)
            end timeout
            """
    }

    init?(bundleID: String) {
        guard let app = Self.allCases.first(where: { $0.bundleID == bundleID }) else { return nil }
        self = app
    }
}
