// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Testing

@testable import Friday

/// A pretend Mac for `Connections`: no WhatsApp data, Chrome, calendar or windows.
@MainActor
final class ConnectionsHarness {
    struct Tile: Equatable {
        var value: String?
        var caption: String
        var button: String?

        init(_ value: String?, _ caption: String, _ button: String? = nil) {
            self.value = value
            self.caption = caption
            self.button = button
        }
    }

    var installed = true
    var reading: Result<WhatsAppDatabase.Report, WhatsAppDatabase.Failure> = .failure(.notFound)
    var web = WhatsAppWebFallback.State.noTab
    var names = true
    var chromeAnswer = ChromeTabs.Access.granted
    var clock = Date(timeIntervalSinceReferenceDate: 0)
    var access = CalendarSource.Access.granted
    var summary: CalendarSource.Summary?
    var log: [String] = []

    var others: [any Connector] = []
    lazy var scheduler = RefreshScheduler(now: { [unowned self] in clock }) { [unowned self] in
        log.append("heavy \($0.rawValue)")
    }
    lazy var connections = Connections(
        whatsapp: WhatsAppConnector(system: whatsappSystem), others: [calendarConnector] + others,
        scheduler: watchesUnread ? scheduler : nil)
    var watchesUnread = false

    private var whatsappSystem: WhatsAppSystem {
        WhatsAppSystem(
            isInstalled: { [unowned self] in installed },
            read: { [unowned self] names in await read(names) },
            readWeb: { [unowned self] in
                log.append("web")
                return web
            },
            isChromeInstalled: { [unowned self] in web != .noChrome },
            openWhatsApp: { [unowned self] in log.append("open") },
            openWhatsAppWeb: { [unowned self] in log.append("open web") },
            askForChrome: { [unowned self] in
                log.append("ask chrome")
                return chromeAnswer
            },
            openSettings: { [unowned self] in log.append("settings \($0)") },
            showsNames: { [unowned self] in names },
            now: { [unowned self] in clock })
    }

    lazy var calendarConnector = CalendarConnector(
        system: CalendarSystem(
            access: { [unowned self] in access },
            summary: { [unowned self] in summary },
            requestAccess: { [unowned self] in
                log.append("ask calendar")
                access = .granted
            },
            openSettings: { [unowned self] in log.append("settings calendars") }))

    private func read(_ names: Bool) -> Result<WhatsAppDatabase.Report, WhatsAppDatabase.Failure> {
        log.append(names ? "read names" : "read")
        return reading
    }

    func whatsapp() async -> Tile {
        await connections.refresh(connections.whatsapp)
        return whatsappNow
    }

    var whatsappNow: Tile { tile(connections.whatsapp) }

    func calendar() async -> Tile {
        await connections.refresh(calendarConnector)
        return tile(calendarConnector)
    }

    func tile(_ connector: any Connector) -> Tile {
        let state = connections.state(of: connector)
        return Tile(state.count.map(String.init), state.caption, state.action?.title)
    }

    /// Clicks the button on a tile.
    func click(_ connector: any Connector) async {
        await connections.state(of: connector).action?.perform(connections)
    }

    static func report(_ names: [String?], muted: Int = 0) -> WhatsAppDatabase.Report {
        .init(
            chats: names.enumerated().map { index, name in
                .init(id: index, name: name, count: 2, kind: .person, muted: index < muted, lastMessage: nil)
            },
            archivedUnreadChats: 0)
    }
}

/// Pins what the Connected tiles say and do.
@MainActor
struct ConnectionsTests {
    typealias Tile = ConnectionsHarness.Tile
    let h = ConnectionsHarness()

    @Test func whatsappBeforeTheFirstReading() {
        #expect(h.whatsappNow == Tile(nil, "Reading WhatsApp…"))
        h.installed = false
        #expect(h.whatsappNow == Tile(nil, "Connect Chrome to count unread chats from WhatsApp Web"))
        #expect(h.connections.totalUnread == 0)
    }

    @Test func whatsappFromItsDatabase() async {
        h.reading = .success(ConnectionsHarness.report([]))
        #expect(await h.whatsapp() == Tile("0", "No unread chats"))
        h.reading = .success(ConnectionsHarness.report(["Mum"]))
        #expect(await h.whatsapp() == Tile("1", "unread chat: Mum"))
        h.reading = .success(ConnectionsHarness.report(["Mum", nil, "Rahul"], muted: 1))
        #expect(await h.whatsapp() == Tile("3", "unread chats: Mum, Unknown +1"))
        h.names = false
        #expect(await h.whatsapp() == Tile("3", "unread chats · 6 messages · 1 muted"))
        #expect(h.connections.totalUnread == 3)
        #expect(h.log == ["read names", "read names", "read names", "read"])
    }

    @Test func whatsappFailures() async {
        h.reading = .failure(.notFound)
        #expect(await h.whatsapp() == Tile(nil, "Open WhatsApp and sign in once", "Open WhatsApp"))
        h.reading = .failure(.blocked)
        #expect(
            await h.whatsapp()
                == Tile(
                    nil, "macOS blocked Friday from WhatsApp's data. Allow it, then reopen Friday", "Allow access"))
        h.reading = .failure(.unreadable)
        #expect(await h.whatsapp() == Tile(nil, "Could not read WhatsApp's data", "Open WhatsApp"))
        #expect(h.connections.totalUnread == 0)
    }

    @Test func aHalfWrittenDatabaseKeepsTheLastReading() async {
        h.reading = .success(ConnectionsHarness.report(["Mum"]))
        _ = await h.whatsapp()
        h.reading = .failure(.unreadable)
        #expect(await h.whatsapp() == Tile("1", "unread chat: Mum"))
        h.reading = .failure(.blocked)
        #expect(await h.whatsapp().value == nil)
    }

    @Test(arguments: [
        (WhatsAppWebFallback.State.unread(1), Tile("1", "unread chat (WhatsApp Web)")),
        (.unread(70), Tile("70", "unread chats (WhatsApp Web)")),
        (.unread(0), Tile("0", "unread chats (WhatsApp Web)")),
        (.needsPermission, Tile(nil, "Connect Chrome to count unread chats from WhatsApp Web", "Connect Chrome")),
        (
            .denied,
            Tile(
                nil, "macOS blocked Friday from WhatsApp's data. Allow it, then reopen Friday", "Allow in Settings")
        ),
        (.noChrome, Tile(nil, "WhatsApp is not installed")),
        (.chromeClosed, Tile(nil, "Open WhatsApp Web in Chrome", "Open WhatsApp Web")),
        (.noTab, Tile(nil, "No WhatsApp Web tab in Chrome", "Open WhatsApp Web")),
    ])
    func whatsappFromChrome(state: WhatsAppWebFallback.State, tile: Tile) async {
        h.installed = false
        h.web = state
        #expect(await h.whatsapp() == tile)
        #expect(h.connections.totalUnread == Int(tile.value ?? "0"))
        #expect(h.log == ["web"])
    }

    @Test func chromeIsAskedAtMostEveryFifteenSeconds() async {
        h.installed = false
        for seconds in [0, 5, 14, 15, 20, 30] {
            h.clock = Date(timeIntervalSinceReferenceDate: TimeInterval(seconds))
            _ = await h.whatsapp()
        }
        #expect(h.log == ["web", "web", "web"])
    }

    @Test func installingOrRemovingWhatsAppSwitchesTheSource() async {
        h.installed = false
        h.web = .unread(70)
        #expect(await h.whatsapp().value == "70")
        h.installed = true
        h.reading = .success(ConnectionsHarness.report(["Mum"]))
        #expect(await h.whatsapp() == Tile("1", "unread chat: Mum"))
        h.installed = false
        h.clock.addTimeInterval(60)
        #expect(await h.whatsapp() == Tile("70", "unread chats (WhatsApp Web)"))
    }

    @Test func checkCommandReadsWithoutOpeningAnything() async {
        h.reading = .success(ConnectionsHarness.report(["Mum"]))
        #expect(
            await h.connections.checkWhatsApp(staysInFront: false)
                == "WhatsApp: 1 unread chat, 2 messages. Latest: Mum (2).")
        #expect(h.log == ["read names"])
        #expect(h.whatsappNow.value == "1")
    }

    @Test func openCommandOpensWhatsAppFirst() async {
        #expect(
            await h.connections.checkWhatsApp(staysInFront: true)
                == "Opened WhatsApp. Open WhatsApp and sign in once.")
        h.reading = .failure(.blocked)
        #expect(
            await h.connections.checkWhatsApp(staysInFront: true)
                == "Opened WhatsApp. Could not read WhatsApp right now.")
        #expect(h.log == ["open", "read names", "open", "read names"])
    }

    @Test func commandsWithoutWhatsAppUseChrome() async {
        h.installed = false
        #expect(await h.connections.checkWhatsApp(staysInFront: false) == "No WhatsApp Web tab is open in Chrome.")
        #expect(h.log == ["web"])
        #expect(
            await h.connections.checkWhatsApp(staysInFront: true)
                == "WhatsApp is not installed. Opened WhatsApp Web in Chrome.")
        h.web = .unread(4)
        // Asking always looks, even within the 15 seconds, and the tile follows.
        #expect(await h.connections.checkWhatsApp(staysInFront: true) == "WhatsApp Web: 4 unread chats.")
        #expect(h.log == ["web", "web", "open web", "web"])
        #expect(h.whatsappNow == Tile("4", "unread chats (WhatsApp Web)"))
    }

    @Test func calendarTile() async {
        let start = Date(timeIntervalSinceReferenceDate: 3600)
        let time = start.formatted(date: .omitted, time: .shortened)
        h.summary = .init(remainingToday: 2, nextTitle: "Physics", nextStart: start)
        #expect(await h.calendar() == Tile("2", "next \(time) · Physics"))
        h.summary = .init(remainingToday: 0, nextTitle: nil, nextStart: nil)
        #expect(await h.calendar() == Tile("0", "nothing else today"))
        h.summary = nil
        #expect(await h.calendar() == Tile(nil, "Today's events"))
        h.access = .denied
        #expect(await h.calendar() == Tile(nil, "Calendar access denied", "Allow in Settings"))
        h.access = .needsPrompt
        #expect(await h.calendar() == Tile(nil, "Today's events", "Connect"))
    }

    @Test func connectingTheCalendarAsksOnceThenShowsTheDay() async {
        h.access = .needsPrompt
        h.summary = .init(remainingToday: 3, nextTitle: nil, nextStart: nil)
        _ = await h.calendar()
        #expect(h.log.isEmpty)
        await h.click(h.calendarConnector)
        #expect(h.log == ["ask calendar"])
        #expect(h.tile(h.calendarConnector) == Tile("3", "nothing else today"))
        // Events are not messages: they never reach the badge.
        #expect(h.connections.totalUnread == 0)
    }

    @Test func buttonsDoWhatTheySay() async {
        _ = await h.whatsapp()
        await h.click(h.connections.whatsapp)
        h.reading = .failure(.blocked)
        _ = await h.whatsapp()
        await h.click(h.connections.whatsapp)
        h.access = .denied
        _ = await h.calendar()
        await h.click(h.calendarConnector)
        #expect(
            h.log == [
                "read names", "open", "read names", "read names", "settings overview", "settings calendars",
            ])
    }

    @Test func chromeButtons() async {
        h.installed = false
        h.web = .needsPermission
        h.chromeAnswer = .denied
        _ = await h.whatsapp()
        await h.click(h.connections.whatsapp)
        #expect(h.log == ["web", "ask chrome", "settings automation"])
        h.web = .denied
        h.clock.addTimeInterval(15)
        _ = await h.whatsapp()
        await h.click(h.connections.whatsapp)
        h.web = .noTab
        h.clock.addTimeInterval(15)
        _ = await h.whatsapp()
        await h.click(h.connections.whatsapp)
        #expect(h.log.suffix(4) == ["web", "settings automation", "web", "open web"])
    }

    @Test func onlyAChangedUnreadCountRunsTheHeavierChecks() async {
        h.watchesUnread = true
        h.reading = .success(ConnectionsHarness.report(["Mum"]))
        _ = await h.whatsapp()
        h.clock.addTimeInterval(120)
        h.reading = .success(ConnectionsHarness.report(["Rahul"]))
        _ = await h.whatsapp()
        h.summary = .init(remainingToday: 3, nextTitle: nil, nextStart: nil)
        _ = await h.calendar()
        #expect(h.log == ["read names", "heavy badgeChange", "read names"])
    }

    @Test func tilesKeepTheirOrderIconsAndSchedule() {
        let whatsapp = h.connections.whatsapp
        #expect(h.connections.connectors.map(\.name) == ["WhatsApp", "Calendar"])
        #expect(whatsapp.bundleID == "net.whatsapp.WhatsApp")
        h.installed = false
        #expect(whatsapp.bundleID == "com.google.Chrome")
        #expect(h.calendarConnector.bundleID == "com.apple.iCal")
        #expect(whatsapp.cadence == .live)
        #expect(h.calendarConnector.cadence == .scheduled)
        #expect(whatsapp.detail?.hint == "Show every unread chat")
        #expect(h.calendarConnector.detail == nil)
    }
}

/// All it takes to connect an app with an unread badge.
private struct FakeBadgeConnector: Connector {
    let id = "fake"
    let name = "Fake Mail"
    let bundleID = "com.example.mail"
    let readBadge: @MainActor () async -> Int?

    func refresh() async -> ConnectorState { .unread(await readBadge()) }
}

@MainActor
struct BadgeConnectorTests {
    typealias Tile = ConnectionsHarness.Tile

    @Test func aBadgeAppGetsATileAndJoinsTheTotal() async {
        var badge: Int? = 4
        let mail = FakeBadgeConnector { badge }
        let h = ConnectionsHarness()
        h.others = [mail]
        h.reading = .success(ConnectionsHarness.report(["Mum"]))
        #expect(h.connections.connectors.map(\.name) == ["WhatsApp", "Calendar", "Fake Mail"])
        #expect(h.tile(mail) == Tile(nil, "Reading Fake Mail…"))

        await h.connections.refresh(mail)
        _ = await h.whatsapp()
        #expect(h.tile(mail) == Tile("4", "unread messages"))
        #expect(h.connections.totalUnread == 5)

        badge = 1
        await h.connections.refresh(mail)
        #expect(h.tile(mail) == Tile("1", "unread message"))
        badge = 0
        await h.connections.refresh(mail)
        #expect(h.tile(mail) == Tile("0", "No unread messages"))
        badge = nil
        await h.connections.refresh(mail)
        #expect(h.tile(mail) == Tile(nil, "No number to read"))
        #expect(h.connections.totalUnread == 1)
    }

    @Test func aSlowReadIsNotStartedTwice() async {
        let (gate, open) = AsyncStream<Void>.makeStream()
        var reads = 0
        let mail = FakeBadgeConnector {
            reads += 1
            for await _ in gate { break }
            return 2
        }
        let h = ConnectionsHarness()
        h.others = [mail]
        let first = Task { await h.connections.refresh(mail) }
        while reads == 0 { await Task.yield() }
        await h.connections.refresh(mail)
        open.yield()
        await first.value
        #expect(reads == 1)
        #expect(h.tile(mail).value == "2")
    }
}
