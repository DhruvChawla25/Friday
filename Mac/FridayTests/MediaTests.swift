// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Testing

@testable import Friday

struct MediaScriptsTests {
    @Test func parsesSpotify() {
        let item = MediaScripts.parseSpotify("playing\tSong\tArtist")
        #expect(item?.title == "Song")
        #expect(item?.subtitle == "Artist")
        #expect(item?.state == .playing)
        #expect(item?.controls.contains(.next) == true)
        #expect(MediaScripts.parseSpotify("paused\tSong\t")?.subtitle == nil)
        #expect(MediaScripts.parseSpotify("closed") == nil)
        #expect(MediaScripts.parseSpotify("stopped") == nil)
    }

    @Test func classifiesOnlyMediaTabs() {
        #expect(MediaScripts.source(forURL: "https://www.youtube.com/watch?v=abc") == .youtube)
        #expect(MediaScripts.source(forURL: "https://www.youtube.com/shorts/abc") == .youtube)
        #expect(MediaScripts.source(forURL: "https://music.youtube.com/watch?v=abc") == .youtubeMusic)
        #expect(MediaScripts.source(forURL: "https://www.youtube.com/") == nil)
        #expect(MediaScripts.source(forURL: "https://web.whatsapp.com/") == nil)
        #expect(MediaScripts.source(forURL: "https://evil.example/https://www.youtube.com/watch") == nil)
    }

    @Test func cleansTitles() {
        #expect(MediaScripts.cleanTitle("(3) Lo-fi beats - YouTube") == "Lo-fi beats")
        #expect(MediaScripts.cleanTitle("Song - YouTube Music") == "Song")
        #expect(MediaScripts.cleanTitle("(Live) Concert - YouTube") == "(Live) Concert")
        #expect(MediaScripts.cleanTitle("YouTube") == "YouTube")
    }

    @Test func parsesChromeLinesWithAndWithoutJavaScript() {
        let text = [
            "1\t11\thttps://www.youtube.com/watch?v=a\t(2) Video A - YouTube\t{\"p\":false,\"s\":\"playing\",\"t\":\"x\",\"a\":\"y\"}",
            "1\t12\thttps://music.youtube.com/watch?v=b\tYouTube Music\t{\"p\":true,\"s\":\"paused\",\"t\":\"Song\",\"a\":\"Band\"}",
            "2\t21\thttps://www.youtube.com/watch?v=c\tVideo C - YouTube\t!ERR 12",
            "2\t22\thttps://example.com/\tNot media\t",
            "garbage",
        ].joined(separator: "\n")
        let reading = MediaScripts.parseBrowser(text)
        #expect(
            reading.items.map(\.id) == [
                "com.google.Chrome:1:11", "com.google.Chrome:1:12", "com.google.Chrome:2:21",
            ])
        #expect(reading.items.allSatisfy { $0.browser == .chrome && $0.bundleID == "com.google.Chrome" })
        #expect(reading.items[0].title == "Video A")
        #expect(reading.items[0].state == .playing)
        #expect(reading.items[1].title == "Song")
        #expect(reading.items[1].subtitle == "Band")
        #expect(reading.items[1].state == .paused)
        #expect(reading.items[2].controls == [.reveal])
        #expect(reading.items[2].state == .unknown)
        #expect(reading.javaScriptBlocked)
    }

    @Test func scriptsOnlyEverContainNumbersFromOutside() {
        let script = MediaScripts.browser(.playPause, in: .brave, window: 5, tab: 9)
        #expect(script.contains("tab id 9 of window id 5"))
        #expect(script.contains("com.brave.Browser"))
        #expect(MediaScripts.browserRead(.brave).contains("com.brave.Browser"))
        #expect(!MediaScripts.readJS.contains("\""))
        #expect(!MediaScripts.toggleJS.contains("\""))
        #expect(!MediaScripts.nextJS.contains("\""))
        #expect(!MediaScripts.previousJS.contains("\""))
        #expect(!MediaScripts.readJS.contains("innerText"))
    }

    @Test func playingComesFirst() {
        func item(_ id: String, _ state: MediaItem.State) -> MediaItem {
            MediaItem(id: id, source: .youtube, title: id, state: state, controls: [])
        }
        let sorted = MediaScripts.sorted([item("a", .paused), item("b", .playing), item("c", .unknown)])
        #expect(sorted.map(\.id) == ["b", "a", "c"])
    }

    @MainActor @Test func describesNowPlaying() {
        let items = [
            MediaItem(id: "s", source: .spotify, title: "Song", subtitle: "Artist", state: .playing, controls: []),
            MediaItem(id: "y", source: .youtube, title: "Video", state: .paused, controls: []),
        ]
        #expect(MediaCenter.describe(items) == "Playing on Spotify: Song by Artist. Paused on YouTube: Video.")
    }
}

struct SystemNowPlayingTests {
    typealias Snapshot = SystemNowPlaying.Snapshot

    @Test func parsesHelperOutput() {
        let line =
            #"{"bundle":"com.google.Chrome","elapsed":340.1,"rate":1,"artist":"Channel","title":"Video","duration":1198.5,"playing":1,"album":""}"#
        let snapshot = SystemNowPlaying.parse(line + "\n")
        #expect(snapshot?.title == "Video")
        #expect(snapshot?.artist == "Channel")
        #expect(snapshot?.album == nil)
        #expect(snapshot?.isPlaying == true)
        #expect(snapshot?.bundleID == "com.google.Chrome")
        #expect(snapshot?.duration == 1198.5)
    }

    @Test func prefersTheParentAppAndFallsBackToRate() {
        let snapshot = SystemNowPlaying.parse(
            #"{"bundle":"com.apple.WebKit.GPU","parent":"com.apple.Safari","title":"T","rate":0}"#)
        #expect(snapshot?.bundleID == "com.apple.Safari")
        #expect(snapshot?.isPlaying == false)
    }

    @Test(arguments: ["{}", "", "not json", #"{"title":"  "}"#])
    func nothingPlaying(_ text: String) {
        #expect(SystemNowPlaying.parse(text) == nil)
    }

    private func tab(_ title: String, state: MediaItem.State = .unknown, js: Bool = false) -> MediaItem {
        MediaItem(
            id: "com.google.Chrome:1:\(title.count)", source: .youtube, title: title, state: state,
            controls: js ? [.reveal, .playPause, .next, .previous] : [.reveal], bundleID: "com.google.Chrome",
            browser: .chrome, chromeWindowID: 1, chromeTabID: title.count)
    }

    private func merge(spotify: MediaItem? = nil, tabs: [MediaItem] = [], _ system: Snapshot?) -> [MediaItem] {
        MediaScripts.merge(spotify: spotify, tabs: tabs, system: system, appName: { "App(\($0))" })
    }

    @Test func playingTabWithoutJavaScriptGetsStateAndSystemControls() {
        let system = Snapshot(
            title: "A very long video title that macOS cuts…", isPlaying: true, bundleID: "com.google.Chrome")
        let items = merge(tabs: [tab("Other video"), tab("A very long video title that macOS cuts short")], system)
        #expect(items.count == 2)
        #expect(items[0].title == "A very long video title that macOS cuts short")
        #expect(items[0].state == .playing)
        #expect(items[0].usesSystemControls)
        #expect(items[0].controls.contains(.next))
        #expect(items[1].state == .unknown)
        #expect(!items[1].usesSystemControls)
    }

    @Test func tabWithJavaScriptKeepsItsOwnControls() {
        let items = merge(
            tabs: [tab("Song", state: .playing, js: true)],
            Snapshot(title: "Song", isPlaying: true, bundleID: "com.google.Chrome"))
        #expect(items.count == 1)
        #expect(!items[0].usesSystemControls)
    }

    @Test func otherAppsBecomeTheirOwnItem() {
        let items = merge(
            tabs: [tab("Video")],
            Snapshot(title: "Track", artist: "Band", isPlaying: false, bundleID: "com.apple.Music"))
        #expect(items.map(\.id) == ["system", "com.google.Chrome:1:5"])
        #expect(items[0].source == .app("App(com.apple.Music)"))
        #expect(items[0].subtitle == "Band")
        #expect(items[0].state == .paused)
        #expect(items[0].usesSystemControls)
        #expect(items[0].bundleID == "com.apple.Music")
    }

    @Test func unreadBrowserTabStillShows() {
        // Brave without Apple Events access: no tabs, but macOS still reports it.
        let items = merge(Snapshot(title: "Video", isPlaying: true, bundleID: "com.brave.Browser"))
        #expect(items.count == 1)
        #expect(items[0].source == .app("App(com.brave.Browser)"))
        #expect(items[0].state == .playing)
    }

    @Test func spotifyIsNotShownTwice() {
        let spotify = MediaScripts.parseSpotify("playing\tSong\tArtist")
        let system = Snapshot(title: "Song", isPlaying: true, bundleID: "com.spotify.client")
        #expect(merge(spotify: spotify, system).map(\.id) == ["spotify"])
        let standIn = merge(system)
        #expect(standIn.count == 1)
        #expect(standIn[0].source == .spotify)
        #expect(standIn[0].usesSystemControls)
    }

    @Test func nothingFromTheSystem() {
        #expect(merge(tabs: [tab("Video")], nil).count == 1)
        #expect(merge(nil).isEmpty)
    }

    @Test func titlesMatchLoosely() {
        #expect(MediaScripts.matches(MediaScripts.normalized("(2) Song - YouTube"), MediaScripts.normalized("song")))
        #expect(!MediaScripts.matches("short", "shorter title"))
        #expect(MediaScripts.matches("a long enough title", "a long enough title that continues"))
    }
}

struct MediaSkillTests {
    @Test(arguments: ["what's playing", "pause music", "next song", "Skip", "previous track", "play"])
    func handlesMediaPhrases(_ text: String) {
        #expect(MediaSkill { _ in "" }.canHandle(Command(text)))
    }

    @Test func ignoresOtherCommands() {
        #expect(!MediaSkill { _ in "" }.canHandle(Command("open spotify")))
        #expect(!MediaSkill { _ in "" }.canHandle(Command("play chess")))
    }

    @Test func routesTheAction() async {
        let skill = MediaSkill { action in "\(action)" }
        #expect(await skill.handle(Command("next song")) == "next")
        #expect(await skill.handle(Command("What's playing?")) == "nowPlaying")
    }
}

struct AppleEventAccessTests {
    @Test func mapsSendErrors() {
        #expect(AppleEventAccess.status(-1743) == .denied)
        #expect(AppleEventAccess.status(-1744) == .notDetermined)
        #expect(AppleEventAccess.status(-1712) == .notDetermined)
        #expect(AppleEventAccess.status(-600) == .notRunning)
        // The app's own error (it ignores the empty request): macOS let it through.
        #expect(AppleEventAccess.status(-1708) == .granted)
        #expect(AppleEventAccess.status(-1728) == .granted)
    }

    @Test func noReplyCountsOnlyForAppsConnectedBefore() {
        // Spotify never replies to the silent raw event.
        #expect(AppleEventAccess.silentStatus(-1712, connectedBefore: true) == .granted)
        #expect(AppleEventAccess.silentStatus(-1712, connectedBefore: false) == .notDetermined)
        #expect(AppleEventAccess.silentStatus(-1743, connectedBefore: true) == .denied)
    }

    @Test func consentScriptsAreHarmlessReads() {
        #expect(MediaApp.spotify.consentScript.contains("get player state"))
        #expect(MediaApp.chrome.consentScript.contains("count windows"))
        #expect(MediaApp.brave.consentScript.contains("com.brave.Browser"))
    }
}
