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

/// Queues everything, and remembers the words it was sent.
private actor RecordingCore: CoreConnecting {
    private(set) var queued: [String] = []

    func send(_ request: CoreLink.Request) async throws(CoreLink.Failure) -> Data {
        queued.append(request.request ?? "")
        return Data(
            #"{"ok":true,"result":{"id":7,"request":"x","state":"queued","agent":null,"updated":1,"result":null}}"#.utf8
        )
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
        #expect(
            BrainRoute(try answer("system_action", "install_app", #"{"app":"Notion"}"#)) == .command("install Notion"))
        #expect(BrainRoute(try answer("system_action", "install_app")) == .notYet("install app"))
        #expect(BrainRoute(try answer("system_action", "media_next")) == .command("next song"))
        #expect(
            BrainRoute(try answer("system_action", "capture", #"{"area":"selection"}"#)) == .command("snip"))
        #expect(
            BrainRoute(try answer("system_action", "set_volume", #"{"level":40}"#))
                == .core("set_volume", ["level": .number(40)]))
        #expect(
            BrainRoute(try answer("system_action", "set_dark_mode", #"{"on":true}"#))
                == .core("set_dark_mode", ["on": .flag(true)]))
        #expect(BrainRoute(try answer("system_action", "steam_library")) == .notYet("steam library"))
        #expect(
            BrainRoute(try answer("system_action", "set_focus", #"{"mode":"study","minutes":25}"#))
                == .core("set_focus", ["mode": .text("study"), "minutes": .number(25)]))
        for skill in ["set_brightness", "set_bluetooth", "note_add"] {
            #expect(BrainRoute(try answer("system_action", skill)) == .core(skill, [:]))
        }
        // Emptying the Trash cannot be undone: this one only counts, and the one that does it is no skill.
        #expect(BrainRoute(try answer("system_action", "empty_trash")) == .core("empty_trash", [:]))
        #expect(BrainRoute(try answer("system_action", "trash.empty")) == .notYet("trash.empty"))
        #expect(
            BrainRoute(try answer("system_action", "my_app", #"{"app":"blog","action":"restart"}"#))
                == .core("my_app", ["app": .text("blog"), "action": .text("restart")]))
        for skill in ["briefing", "tasks_list", "server_status", "usage", "agents_list", "study_mode"] {
            #expect(BrainRoute(try answer("system_action", skill)) == .core(skill, [:]))
        }
        // These need a new permission from you first.
        for skill in ["steam_friends", "web_search", "mail_unread", "whatsapp_draft"] {
            #expect(BrainRoute(try answer("system_action", skill)) == .notYet(skill.replacing("_", with: " ")))
        }
        // An action without its argument is not guessed at.
        #expect(BrainRoute(try answer("system_action", "quit_app")) == .notYet("quit app"))
    }

    @Test func timersGoToTheTimerSkill() async throws {
        #expect(
            BrainRoute(try answer("system_action", "timer_set", #"{"minutes":1.5,"label":"the tea"}"#))
                == .timer(.set(seconds: 90, label: "tea")))
        #expect(BrainRoute(try answer("system_action", "timer_set")) == .timer(.set(seconds: nil, label: nil)))
        #expect(BrainRoute(try answer("system_action", "timer_list")) == .timer(.list(.any)))
        #expect(
            BrainRoute(try answer("system_action", "timer_cancel", #"{"label":"tea"}"#))
                == .timer(.cancel(.label("tea"))))

        // The model said 90 minutes; the user said 90 seconds.
        let ask =
            #"{"ok":true,"result":{"intent":"system_action","skill":"timer_set","args":{"minutes":90},"reply":""}}"#
        let store = await TimerStore(defaults: ForgetfulDefaults())
        let registry = SkillRegistry(
            skills: [TimerSkill(store: store)], brain: Brain(connector: FakeBrainCore(answers: ["ask": ask])))
        _ = await registry.respond(to: "count ninety seconds down for me")
        #expect(await store.timers.map(\.duration) == [90])
        await store.cancel(store.timers)
    }

    @Test func calendarAndRemindersGoToTheirSkill() throws {
        #expect(
            BrainRoute(try answer("system_action", "calendar_list", #"{"range":"today","calendar":"google"}"#))
                == .agenda(.events(range: "today", calendar: "google")))
        #expect(
            BrainRoute(try answer("system_action", "calendar_add", #"{"title":"Lab","when":"tomorrow","minutes":120}"#))
                == .agenda(.addEvent(title: "Lab", minutes: 120)))
        #expect(
            BrainRoute(try answer("system_action", "reminders_list", #"{"range":"all"}"#))
                == .agenda(.reminders(range: "all")))
        #expect(
            BrainRoute(try answer("system_action", "reminder_add", #"{"title":"Pay rent"}"#))
                == .agenda(.addReminder(title: "Pay rent", due: nil)))
        // Without a title the skill asks which one.
        #expect(BrainRoute(try answer("system_action", "reminder_done")) == .agenda(.complete(title: nil)))
    }

    @Test func otherDaysAreWorkedOutHere() throws {
        let monday = try Date("2026-12-21T12:00:00Z", strategy: .iso8601)
        #expect(BrainRoute.day(offset: 1, from: monday)?.contains("22") == true)
        #expect(BrainRoute.day(offset: -1, from: monday)?.hasPrefix("Yesterday was") == true)
        #expect(BrainRoute.day(offset: 1_000_000) == nil)
        #expect(BrainRoute(try answer("system_action", "date", #"{"day_offset":0}"#)) == .command("what day is it"))
    }

    @Test func coreActionsReplyInCoresWords() async throws {
        let ask =
            #"{"ok":true,"result":{"intent":"system_action","skill":"set_volume","args":{"level":40},"reply":""}}"#
        let done = #"{"ok":true,"result":"Volume is at 40."}"#
        #expect(await registry(["ask": ask, "act": done]).respond(to: "make it 40 loud") == "Volume is at 40.")
        let no = #"{"ok":false,"error":"Volume goes from 0 to 100."}"#
        #expect(await registry(["ask": ask, "act": no]).respond(to: "x y") == "Volume goes from 0 to 100.")
        let sent = try JSONEncoder().encode(CoreLink.Request.act("set_wifi", ["on": .flag(false)]))
        #expect(String(decoding: sent, as: UTF8.self).contains(#""on":false"#))
    }

    @Test func prioritiesAndCoursesAreCoresWork() throws {
        #expect(
            BrainRoute(try answer("system_action", "prioritize", #"{"range":"this_week"}"#))
                == .core("prioritize", ["range": .text("this_week")]))
        #expect(
            BrainRoute(
                try answer("system_action", "course_profile", #"{"course":"Maths","credits":4,"exam_date":null}"#))
                == .core("course_profile", ["course": .text("Maths"), "credits": .number(4), "exam_date": .other]))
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

    @Test func privateWorkIsQueuedAsPrivate() async throws {
        let ask =
            #"{"ok":true,"result":{"intent":"delegate","task_type":"private","skill":null,"args":{},"reply":""}}"#
        #expect(
            BrainRoute(try CoreLink.decode(BrainAnswer.self, from: Data(ask.utf8))) == .queue(isPrivate: true))
        #expect(BrainRoute(try answer("delegate")) == .queue(isPrivate: false))
        let core = RecordingCore()
        _ = await Brain(connector: core).queue("sort the pictures", isPrivate: true)
        _ = await Brain(connector: core).queue("build me a site", isPrivate: false)
        // Core keeps a task with "Private" in it on local models.
        #expect(await core.queued == ["Private: sort the pictures", "build me a site"])
    }

    private static let unknown = #"{"ok":true,"result":{"intent":"unknown","skill":null,"args":{},"reply":""}}"#

    @Test func aLocalModelAnswersWhatTheBrainCannot() async {
        let act = #"{"ok":true,"result":"Light scatters.\nFrom Qwen on this Mac."}"#
        let knows = registry(["ask": Self.unknown, "act": act])
        #expect(await knows.respond(to: "why is the sky blue") == "Light scatters.\nFrom Qwen on this Mac.")
        // Not a question, so nothing to answer.
        #expect(await knows.respond(to: "blah blah").hasPrefix("Command not recognised."))
        // The brain's model is missing, but the general one is there.
        #expect(await registry(["act": act]).respond(to: "why is the sky blue").hasPrefix("Light scatters."))
    }

    @Test func theBrainsOwnAnswerIsOnlyTheSecondChoice() async {
        let ask =
            #"{"ok":true,"result":{"intent":"answer","skill":null,"args":{},"reply":"William Shakespeare, sir."}}"#
        let act = #"{"ok":true,"result":"Jane Austen."}"#
        let both = registry(["ask": ask, "act": act])
        #expect(await both.respond(to: "who wrote Pride and Prejudice") == "Jane Austen.")
        #expect(await both.respond(to: "how are you") == "William Shakespeare, sir.")
        #expect(await both.respond(to: "good morning") == "William Shakespeare, sir.")
        #expect(await registry(["ask": ask]).respond(to: "who wrote it") == "William Shakespeare, sir.")
        // A refusal stays one.
        let refuse = #"{"ok":true,"result":{"intent":"refuse","skill":null,"args":{},"reply":"Blocked."}}"#
        #expect(await registry(["ask": refuse, "act": act]).respond(to: "can Instagram be shown") == "Blocked.")
    }

    @Test func theAnswerIsNeverCarriedOut() async {
        let act = #"{"ok":true,"result":"open Safari"}"#
        #expect(await registry(["ask": Self.unknown, "act": act]).respond(to: "what now") == "open Safari")
    }

    @Test(arguments: [
        #"{"ok":false,"error":"I do not know."}"#, #"{"ok":false,"error":"unknown action"}"#,
        #"{"ok":true,"result":""}"#,
        nil,
    ])
    func noAnswerBecomesTheOffer(act: String?) async {
        var answers = ["ask": Self.unknown]
        answers["act"] = act
        #expect(await registry(answers).respond(to: "who won the match yesterday") == Persona.offerToAskClaude)
    }

    @Test func questionsAreTold() {
        for said in ["why is the sky blue", "What's a prime number", "tell me about bees", "tomatoes are fruit?"] {
            #expect(Command(said).isQuestion, "\(said)")
        }
        for said in ["build me a site", "blah blah", "open Mail", "tell Mum I am late"] {
            #expect(!Command(said).isQuestion, "\(said)")
        }
    }

    @Test func withoutCoreNothingChanges() async {
        let plain = await SkillRegistry(skills: [ParrotSkill()]).respond(to: "blah blah")
        #expect(await registry([:]).respond(to: "blah blah") == plain)
    }
}
