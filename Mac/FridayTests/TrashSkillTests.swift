// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Testing

@testable import Friday

/// Notes what it was asked, and answers per operation.
private actor FakeTrashCore: CoreConnecting {
    private(set) var asked: [CoreLink.Request] = []
    private let answers: [String: String]

    init(_ answers: [String: String] = [:]) { self.answers = answers }

    func send(_ request: CoreLink.Request) async throws(CoreLink.Failure) -> Data {
        asked.append(request)
        guard let answer = answers[request.op] else { throw .notRunning }
        return Data(answer.utf8)
    }
}

struct TrashSkillTests {
    private static let answers = [
        "act": #"{"ok":true,"result":"The Trash has 2 items."}"#,
        "trash.empty": #"{"ok":true,"result":"The Trash is empty."}"#,
    ]

    @Test func askingOnlyAsks() async {
        let core = FakeTrashCore(Self.answers)
        let registry = SkillRegistry(skills: [TrashSkill(connector: core)])
        #expect(await registry.respond(to: "Empty the Trash.") == "The Trash has 2 items.")
        #expect(await core.asked == [.act("empty_trash", [:])])
    }

    @Test func onlyYourFullSentenceEmptiesIt() async {
        let core = FakeTrashCore(Self.answers)
        let skill = TrashSkill(connector: core)
        // As speech writes it.
        let reply = await SkillRegistry(skills: [skill]).respond(to: "Empty the trash for good.")
        #expect(reply == "The Trash is empty.")
        #expect(await core.asked == [.emptyTrash(TrashSkill.sentence)])
        for near in ["yes", "don't empty the trash for good", "empty the trash for good now", "say empty the trash"] {
            #expect(!skill.canHandle(Command(near)), "\(near)")
        }
    }

    @Test func theModelCannotSayTheSentence() async {
        let ask =
            #"{"ok":true,"result":{"intent":"system_action","skill":"trash.empty","args":{},"reply":""}}"#
        let core = FakeTrashCore(Self.answers.merging(["ask": ask]) { $1 })
        let brain = Brain(connector: core)
        let registry = SkillRegistry(skills: [TrashSkill(connector: core)], brain: brain)
        #expect(await registry.respond(to: "clear out the rubbish") == Persona.notYet("trash.empty"))
        // Even a command that is the sentence itself does not reach the Trash.
        #expect(await registry.follow(.command(TrashSkill.sentence), Command("tidy up"), brain) == nil)
        #expect(await !core.asked.contains { $0.op == "trash.empty" })
    }

    @Test func withoutCoreItClaimsNothing() async {
        let skill = TrashSkill(connector: FakeTrashCore())
        #expect(await skill.handle(Command("empty trash")).contains("cannot see the Trash"))
        #expect(await skill.handle(Command(TrashSkill.sentence)).contains("Look in the Trash"))
        let no = TrashSkill(connector: FakeTrashCore(["trash.empty": #"{"ok":false,"error":"Still 1 item."}"#]))
        #expect(await no.handle(Command(TrashSkill.sentence)) == "Still 1 item.")
    }
}
