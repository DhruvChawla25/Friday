// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Testing

@testable import Friday

/// The intents share IntentBridge's static hooks, so these run one at a time.
@MainActor
@Suite(.serialized)
struct IntentTests {
    final class Recorder {
        var commands: [String] = []
        var dashboardShown = 0
    }

    func install(_ recorder: Recorder) {
        IntentBridge.run = { command in
            recorder.commands.append(command)
            return "reply to \(command)"
        }
        IntentBridge.showDashboard = { recorder.dashboardShown += 1 }
    }

    @Test func intentsSendTheSameCommandsAsTyping() async throws {
        let recorder = Recorder()
        install(recorder)
        _ = try await WhatsRunningIntent().perform()
        _ = try await CheckWhatsAppIntent().perform()
        var close = CloseAppIntent()
        close.app = "  Spotify "
        _ = try await close.perform()
        #expect(recorder.commands == ["what's running", "check whatsapp", "close Spotify"])
    }

    @Test func openDashboardShowsIt() async throws {
        let recorder = Recorder()
        install(recorder)
        _ = try await OpenDashboardIntent().perform()
        #expect(recorder.dashboardShown == 1)
        #expect(recorder.commands.isEmpty)
    }

    @Test func blankAppNameIsNotSent() {
        #expect(IntentBridge.closeCommand(for: "   ") == nil)
        #expect(IntentBridge.closeCommand(for: "Notes") == "close Notes")
    }

    @Test func commandsRouteToTheIntendedSkills() {
        let registry = RoutingEvaluationTests.makeRegistry()
        #expect(registry.skill(for: Command("what's running"))?.name == "Running apps")
        #expect(registry.skill(for: Command("check whatsapp"))?.name == "WhatsApp")
        #expect(registry.skill(for: Command("close Spotify"))?.name == "Quit app")
    }

    @Test func everyIntentHasAShortcut() {
        #expect(FridayShortcuts.appShortcuts.count == 4)
    }
}
