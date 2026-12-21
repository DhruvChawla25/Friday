// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Testing

@testable import Friday

private struct FakeBrainCore: CoreConnecting {
    var answers: [String: String] = [:]

    func send(_ request: CoreLink.Request) async throws(CoreLink.Failure) -> Data {
        guard let answer = answers[request.op] else { throw .notRunning }
        return Data(answer.utf8)
    }
}

/// Repeats the command it got, so tests see what the brain chose.
private struct ParrotSkill: Skill {
    let name = "Parrot"
    let example = "open Safari"
    func canHandle(_ command: Command) -> Bool { command.normalized.hasPrefix("open ") }
    func handle(_ command: Command) async -> String { "ran: \(command.raw)" }
}

struct BrainTests {
    private func answer(_ intent: String, _ skill: String? = nil, _ args: String = "{}", reply: String = "")
        throws -> BrainAnswer
    {
        let skill = skill.map { "\"\($0)\"" } ?? "null"
        let json = #"{"intent":"\#(intent)","skill":\#(skill),"args":\#(args),"reply":"\#(reply)"}"#
        return try JSONDecoder().decode(BrainAnswer.self, from: Data(json.utf8))
    }

    private func registry(_ answers: [String: String]) -> SkillRegistry {
        SkillRegistry(skills: [ParrotSkill()], brain: Brain(connector: FakeBrainCore(answers: answers)))
    }

    @Test func actionsBecomeCommandsFridayKnows() throws {
        #expect(
            BrainRoute(try answer("system_action", "open_app", #"{"app":"Spotify"}"#)) == .command("open Spotify"))
        #expect(BrainRoute(try answer("system_action", "media_next")) == .command("next song"))
        #expect(
            BrainRoute(try answer("system_action", "capture", #"{"area":"selection"}"#)) == .command("snip"))
        #expect(
            BrainRoute(try answer("system_action", "set_volume", #"{"level":40}"#)) == .notYet("set volume"))
        #expect(BrainRoute(try answer("system_action", "date", #"{"day_offset":1}"#)) == .notYet("date"))
        // An action without its argument is not guessed at.
        #expect(BrainRoute(try answer("system_action", "quit_app")) == .notYet("quit app"))
    }

    @Test func wipingMemoryIsNeverAGuess() throws {
        guard case .say? = BrainRoute(try answer("system_action", "memory_wipe")) else {
            Issue.record("must only explain how to wipe memory")
            return
        }
    }

    @Test func uselessAnswersAreIgnored() throws {
        #expect(BrainRoute(try answer("unknown", reply: "Hm")) == nil)
        #expect(BrainRoute(try answer("answer", reply: " ")) == nil)
        #expect(BrainRoute(try answer("system_action")) == nil)
    }

    @Test func everyBrainCommandHasASkill() throws {
        let registry = SkillRegistry(skills: [
            TimeSkill(), MediaSkill(perform: { _ in "" }), WhatsAppSkill(check: { _ in "" }),
        ])
        for skill in [
            "time", "date", "media_play", "media_pause", "media_next", "media_previous", "now_playing",
            "whatsapp_unread",
        ] {
            guard case .command(let text)? = BrainRoute(try answer("system_action", skill)) else {
                Issue.record("\(skill) should be a command")
                continue
            }
            #expect(registry.skill(for: Command(text)) != nil, "\(skill): \(text)")
        }
        #expect(CaptureCommandParser.parse(Command("snip")) == .snip)
        #expect(CaptureCommandParser.parse(Command("screenshot")) == .screenshot)
    }

    @Test func unknownWordsGoThroughTheBrain() async {
        let ask =
            #"{"ok":true,"result":{"intent":"system_action","skill":"open_app","args":{"app":"Notes"},"reply":""}}"#
        #expect(await registry(["ask": ask]).respond(to: "notes khol do") == "ran: open Notes")
        // A command Friday knows never waits for the brain.
        #expect(await registry(["ask": ask]).respond(to: "open Mail") == "ran: open Mail")
    }

    @Test func agentWorkIsQueuedAndSaysSo() async {
        let ask = #"{"ok":true,"result":{"intent":"delegate","skill":null,"args":{},"reply":"On it."}}"#
        let add =
            #"{"ok":true,"result":{"id":7,"request":"x","state":"queued","agent":null,"updated":1,"result":null}}"#
        #expect(await registry(["ask": ask, "tasks.add": add]).respond(to: "build me a site") == Persona.queued(7))
        // Not queued after all: never claim it was.
        #expect(await registry(["ask": ask]).respond(to: "build me a site").hasPrefix("Command not recognised."))
    }

    @Test func withoutCoreNothingChanges() async {
        let plain = await SkillRegistry(skills: [ParrotSkill()]).respond(to: "blah blah")
        #expect(await registry([:]).respond(to: "blah blah") == plain)
    }
}
