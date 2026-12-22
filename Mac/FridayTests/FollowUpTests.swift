// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Testing

@testable import Friday

private actor Heard {
    private(set) var prompts: [String] = []
    func add(_ prompt: String) { prompts.append(prompt) }
}

private struct FakeModel: CoreConnecting {
    var intent: String
    func send(_ request: CoreLink.Request) async throws(CoreLink.Failure) -> Data {
        guard request.op == "ask" else { throw .refused("unknown action") }
        return Data(#"{"ok":true,"result":\#(intent)}"#.utf8)
    }
}

private struct Installed: AppLaunching {
    var apps: Set<String> = ["terminal", "notes"]
    @MainActor func launchApp(named name: String) async -> LaunchResult {
        apps.contains(name.lowercased()) ? .launched(name) : .notFound
    }
}

/// The conversation from 23 December 2026, when Friday lost the thread.
@MainActor
struct FollowUpTests {
    private let heard = Heard()

    private func assistant(model: String? = nil, now: @escaping @MainActor () -> Date = { .now }) -> Assistant {
        let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        let memory = MemoryStore(fileURL: folder.appending(path: "m.txt"), defaultsSuite: "test.\(UUID().uuidString)")
        memory.isEnabled = true
        let heard = heard
        let skills: [any Skill] = [
            AgentPromptSkill { _, args in
                if case .text(let prompt)? = args["prompt"] { await heard.add(prompt) }
                return "Copied."
            },
            MediaSkill { _ in "Previous on Spotify." }, TimeSkill(),
            OpenAppSkill(launcher: Installed(), terminal: { "terminal: \($0 ?? "new")" }), MemorySkill(memory: memory),
        ]
        return Assistant(
            memory: memory,
            registry: SkillRegistry(skills: skills, brain: model.map { Brain(connector: FakeModel(intent: $0)) }),
            now: now)
    }

    private static func action(_ skill: String, _ args: String = "{}") -> String {
        #"{"intent":"system_action","skill":"\#(skill)","args":\#(args),"reply":""}"#
    }

    @Test func theNextWordsAreThePrompt() async {
        let friday = assistant()
        #expect(await friday.submit("Ask Claude.") == "What should I ask Claude?")
        #expect(await friday.submit("how is the watch project going today") == "Copied.")
        #expect(await heard.prompts == ["how is the watch project going today"])
    }

    @Test func pointingBackMeansTheEarlierRequest() async {
        let friday = assistant(model: Self.action("web_search"))
        #expect(await friday.submit("Give me updates on the watch project") == Persona.offerInsteadOfSearch)
        await friday.submit("Ask Claude")
        await friday.submit("The question I had just asked you before")
        #expect(await heard.prompts == ["Give me updates on the watch project"])
    }

    @Test func yesHandsTheRequestToClaude() async {
        let friday = assistant(model: Self.action("web_search"))
        await friday.submit("latest news about Rust")
        #expect(await friday.submit("Yes please.") == "Copied.")
        #expect(await heard.prompts == ["latest news about Rust"])
        await friday.submit("latest news about Swift")
        #expect(await friday.submit("no") == "All right.")
        #expect(await heard.prompts.count == 1)
    }

    @Test func yesAlsoWorksWhenTheLocalModelDidNotKnow() async {
        // This Core refuses `answer`, as an old one does.
        let friday = assistant(model: #"{"intent":"unknown","skill":null,"args":{},"reply":""}"#)
        #expect(await friday.submit("Who invented the zip?") == Persona.offerToAskClaude)
        #expect(await friday.submit("yes") == "Copied.")
        #expect(await heard.prompts == ["Who invented the zip?"])
    }

    @Test func aCommandOrALongPauseIsNotAnAnswer() async {
        var clock = Date(timeIntervalSinceReferenceDate: 0)
        let friday = assistant(now: { clock })
        await friday.submit("ask claude")
        #expect(await friday.submit("open terminal") == "Opened terminal.")
        await friday.submit("ask claude")
        clock.addTimeInterval(FollowUp.lifetime + 1)
        await friday.submit("tidy my desk")
        #expect(await heard.prompts.isEmpty)
    }

    @Test func addToMemoryAsksAndThenSaves() async {
        let friday = assistant()
        #expect(await friday.submit("Add to memory.") == Persona.rememberWhat)
        #expect(await friday.submit("My lab is in block C") == Persona.memorySaved)
        #expect(friday.memory.facts() == ["My lab is in block C"])
    }

    @Test func theModelsWildGuessesAreNotCarriedOut() async {
        let song = assistant(model: Self.action("media_previous"))
        #expect(await song.submit("The question I had just asked you before") == Persona.offerToAskClaude)
        #expect(await song.submit("go back a song") == "Previous on Spotify.")
        let app = assistant(model: Self.action("open_app", #"{"app":"Quinn"}"#))
        #expect(
            await app.submit("If you do not have an answer use the local models like Quinn") == Persona.offerToAskClaude
        )
    }

    @Test func anOldCoreIsNamedAsTheReason() async {
        #expect(await Brain(connector: FakeModel(intent: "{}")).act("open_terminal", [:]) == Persona.coreIsOld)
    }

    @Test func claudeIsKnownByWhatSpeechMakesOfIt() {
        #expect(AgentPromptSkill.parse(Command("ask cloud to check it"))?.prompt == "check it")
        #expect(AgentPromptSkill.parse(Command("ask clot code to check it"))?.agent == .claude)
        #expect(AgentPromptSkill.parse(Command("ask cloudy skies")) == nil)
    }

    @Test(arguments: [
        ("Open code", "terminal: opencode"), ("Open open code in terminal", "terminal: opencode"),
        ("Right, open code in terminal.", "terminal: opencode"), ("Leave Quinn, open open code", "terminal: opencode"),
        ("Quinn is not an application, it is a model. Open code.", "terminal: opencode"),
        ("Quinn is Q W E N. It's a model on the laptop right now. Use it via open code.", "terminal: opencode"),
        ("open clot code", "terminal: claude-code"), ("Open new new terminal.", "terminal: new"),
        ("Open a new terminal window", "terminal: new"), ("A new window in terminal", "terminal: new"),
        ("Open terminal.", "Opened terminal."), ("open the Notes app", "Opened Notes."),
        ("open Quinn", "Quinn is an AI model, not an app. Say \"open OpenCode\" to use it there."),
        ("open Foo", "No app named \"Foo\" is installed."),
    ])
    func openingThings(said: String, reply: String) async {
        #expect(await assistant().submit(said) == reply)
    }

    @Test func notesAboutAToolDoNotOpenIt() {
        for said in ["remember this, open code", "don't open claude code", "how do I use claude code"] {
            #expect(OpenRequest.parse(Command(said)) == nil, "\(said)")
        }
    }
}
