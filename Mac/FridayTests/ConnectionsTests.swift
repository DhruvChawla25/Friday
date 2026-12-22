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
    var clock = Date(timeIntervalSinceReferenceDate: 0)
    var access = CalendarSource.Access.granted
    var summary: CalendarSource.Summary?
    var log: [String] = []

    lazy var connections = Connections(
        whatsapp: WhatsAppSystem(
            isInstalled: { [unowned self] in installed },
            read: { [unowned self] names in await read(names) },
            readWeb: { [unowned self] in
                log.append("web")
                return web
            },
            isChromeInstalled: { [unowned self] in web != .noChrome },
            openWhatsApp: { [unowned self] in log.append("open") },
            openWhatsAppWeb: { [unowned self] in log.append("open web") },
            showsNames: { [unowned self] in names },
            now: { [unowned self] in clock }),
        calendar: CalendarSystem(
            access: { [unowned self] in access },
            summary: { [unowned self] in summary },
            requestAccess: { [unowned self] in
                log.append("ask calendar")
                access = .granted
            }))

    private func read(_ names: Bool) -> Result<WhatsAppDatabase.Report, WhatsAppDatabase.Failure> {
        log.append(names ? "read names" : "read")
        return reading
    }

    var section: ConnectedSection { ConnectedSection(connections: connections) }

    func whatsapp() async -> Tile {
        await connections.refreshWhatsApp()
        return whatsappNow
    }

    var whatsappNow: Tile { Tile(section.whatsappValue, section.whatsappCaption, section.whatsappAction?.title) }

    func calendar() async -> Tile {
        connections.refreshCalendar()
        return Tile(
            connections.calendar.map { String($0.remainingToday) }, section.calendarCaption,
            section.calendarAction?.title)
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
        await h.connections.connectCalendar()
        #expect(h.log == ["ask calendar"])
        #expect(h.connections.calendar?.remainingToday == 3)
        // Events are not messages: they never reach the badge.
        #expect(h.connections.totalUnread == 0)
    }
}
