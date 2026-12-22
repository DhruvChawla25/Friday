// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Testing

@testable import Friday

struct AgentPromptSkillTests {
    private typealias Request = AgentPromptSkill.Request

    private func parse(_ text: String) -> Request? { AgentPromptSkill.parse(Command(text)) }

    @Test func namesTheAgentAndKeepsYourWords() {
        #expect(
            parse("ask Claude to summarise my notes") == Request(agent: .claude, prompt: "summarise my notes"))
        #expect(
            parse("Please ask antigravity to fix the README in Friday")
                == Request(agent: .antigravity, prompt: "fix the README in Friday"))
        #expect(parse("ask Stitch to design a login page") == Request(agent: .stitch, prompt: "design a login page"))
        #expect(
            parse("tell claude code: what is a monad?") == Request(agent: .claude, prompt: "what is a monad?"))
        #expect(parse("ask Claude tomorrow's date") == Request(agent: .claude, prompt: "tomorrow's date"))
        #expect(parse("ask claude to write:\n- one\n- two")?.prompt == "write:\n- one\n- two")
    }

    @Test(arguments: [
        "ask me later", "ask", "ask Claudia to call me", "ask claude's opinion", "ask mum about Claude",
        "remember to ask Claude about the bug", "open Claude", "tell me a joke", "task claude to do it",
        "how do I stitch a shirt", "what is antigravity",
    ])
    func leavesOrdinarySentencesAlone(text: String) {
        #expect(parse(text) == nil)
    }

    @Test(arguments: [
        "ask Claude in the background to tidy my code", "in the background, ask Claude to tidy my code",
        "ask Claude to tidy my code in the background.",
    ])
    func background(text: String) {
        #expect(parse(text) == Request(agent: .claude, prompt: "tidy my code", background: true))
    }

    @Test func anywayCountsOnlyRightAfterTheName() {
        #expect(
            parse("ask Claude anyway to explain my blood test")
                == Request(agent: .claude, prompt: "explain my blood test", anyway: true))
        #expect(parse("ask Claude to explain my blood test anyway")?.anyway == false)
        #expect(
            parse("ask claude anyway in the background to x")
                == Request(agent: .claude, prompt: "x", background: true, anyway: true))
    }

    @Test func sendsOneActionAndRepeatsCoresWords() async {
        let skill = AgentPromptSkill { name, args in
            #expect(name == "ask_agent")
            #expect(
                args == [
                    "agent": .text("stitch"), "prompt": .text("design a login page"), "background": .flag(false),
                    "anyway": .flag(false),
                ])
            return "Core said so."
        }
        #expect(await skill.handle(Command("ask Stitch to design a login page")) == "Core said so.")
    }

    @Test func asksForAPromptAndSaysWhenCoreIsOff() async {
        let empty = AgentPromptSkill { _, _ in
            Issue.record("nothing to hand over")
            return nil
        }
        for text in ["ask Claude", "ask claude to", "ask Claude?"] {
            #expect(await empty.handle(Command(text)) == "What should I ask Claude?")
        }
        let off = AgentPromptSkill { _, _ in nil }
        #expect(await off.handle(Command("ask Claude to x")).contains("did not answer"))
    }

    /// Other skills look for words anywhere, so this one has to come first.
    @Test @MainActor func comesBeforeSkillsThatMatchWordsInside() {
        let registry = RoutingEvaluationTests.makeRegistry()
        for text in ["ask Claude what can I install", "ask Claude to play music", "ask Stitch to take a screenshot"] {
            #expect(registry.skill(for: Command(text))?.name == "Ask an AI", "\(text)")
        }
    }

    /// Handing text to an online AI is never the local model's idea.
    @Test func theModelCannotChooseIt() throws {
        let json = #"{"intent":"system_action","skill":"ask_agent","args":{"agent":"claude","prompt":"x"},"reply":""}"#
        let answer = try JSONDecoder().decode(BrainAnswer.self, from: Data(json.utf8))
        #expect(BrainRoute(answer) == .notYet("ask agent"))
    }
}
