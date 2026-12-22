// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Testing

@testable import Friday

@MainActor
struct ProjectSkillTests {
    @Test(arguments: [
        "give me updates on the Tea Timer project",
        "Give me updates on the Tea Timer project that I built using Claude.",
        "give me an update on my Tea Timer project I made with Claude Code",
        "Update me about the Tea Timer project",
        "Friday, please update me on Tea Timer project",
        "any updates on the Tea Timer project?",
        "how is the Tea Timer project going?",
        "How’s my Tea Timer project coming along",
        "status of the Tea Timer project",
        "what's the current status of the Tea Timer project today?",
        "what did I last do on Tea Timer project",
        "what did I last do on the Tea Timer project?",
    ])
    func findsTheName(text: String) {
        #expect(ProjectSkill.project(in: Command(text)) == "Tea Timer")
        #expect(RoutingEvaluationTests.makeRegistry().skill(for: Command(text))?.name == "Project")
    }

    @Test(arguments: [
        "remind me to finish the project", "remind me to check the status of the tea project",
        "remember that the status of the tea project is green", "open the project folder", "open the tea project",
        "how is the project going", "update me about the project", "give me updates on the weather",
        "how is the weather", "status of the project manager job", "how is the tea project",
        "how is the tea project manager doing", "give me updates on the meeting about the tea project",
        "update me about my group project", "what did I last do on Tuesday", "start a new project",
        "what time is the project meeting", "ask Claude to update me about the tea project",
        "tell claude: give me updates on the tea project", "when is the tea project due",
        "update me about the tea project and play music",
    ])
    func leavesOtherSentencesAlone(text: String) {
        #expect(RoutingEvaluationTests.makeRegistry().skill(for: Command(text))?.name != "Project")
    }

    @Test func claudeKeepsWhatIsMeantForIt() {
        let text = "ask Claude to update me about the Tea Timer project"
        #expect(RoutingEvaluationTests.makeRegistry().skill(for: Command(text))?.name == "Ask an AI")
    }

    @Test func sendsOneActionAndRepeatsCoresWords() async {
        let skill = ProjectSkill { name, args in
            #expect(name == "project_status")
            #expect(args == ["project": .text("Tea Timer")])
            return "Core said so."
        }
        #expect(await skill.handle(Command("update me about the Tea Timer project")) == "Core said so.")
    }

    @Test func saysWhenCoreIsOff() async {
        let skill = ProjectSkill { _, _ in nil }
        #expect(await skill.handle(Command("status of the tea project")).contains("Core did not answer"))
    }
}
