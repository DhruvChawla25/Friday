// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Testing

@testable import Friday

private struct Apps: AppLaunching {
    static let installed = [
        "Safari", "Notes", "Spotify", "Calendar", "The Unarchiver", "A Better Finder Rename", "My Tunes",
        "New York Times", "Windows App", "News", "No Man's Sky", "Terminal",
    ]
    @MainActor func launchApp(named name: String) async -> LaunchResult {
        // Like the real one: the exact name, then a word that starts with the query.
        let query = name.lowercased()
        let found =
            Self.installed.first { $0.lowercased() == query }
            ?? Self.installed.first { " \($0.lowercased())".contains(" \(query)") }
        return found.map(LaunchResult.launched) ?? .notFound
    }
}

private struct Running: AppQuitting {
    @MainActor func runningApps() -> [RunningAppInfo] {
        ["Safari", "Spotify", "TextEdit", "Notes", "Finder"].enumerated().map {
            RunningAppInfo(name: $1, bundleID: nil, pid: pid_t($0))
        }
    }
    @MainActor func terminate(_ app: RunningAppInfo) -> Bool { true }
}

private struct Screen: CapturePerforming {
    @MainActor func capture(_ kind: CaptureKind) async -> CaptureOutcome { .failed("\(kind)") }
}

/// Core, which would really empty the Trash.
private struct TrashCore: CoreConnecting {
    func send(_ request: CoreLink.Request) async throws(CoreLink.Failure) -> Data {
        Data(#"{"ok":true,"result":"\#(request.op == "trash.empty" ? "Trash emptied" : "Trash counted")"}"#.utf8)
    }
}

private struct Model: CoreConnecting {
    var action: String
    func send(_ request: CoreLink.Request) async throws(CoreLink.Failure) -> Data {
        guard request.op == "ask" else { throw .refused("unknown action") }
        return Data(#"{"ok":true,"result":{"intent":"system_action",\#(action),"reply":""}}"#.utf8)
    }
}

/// What people really say, through the app's own list of skills with nothing real behind it.
@MainActor
struct SpokenPhraseTests {
    private let agenda = FakeAgenda()

    private func assistant(model: String? = nil) -> Assistant {
        let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        let memory = MemoryStore(fileURL: folder.appending(path: "m.txt"), defaultsSuite: "test.\(UUID().uuidString)")
        memory.isEnabled = true
        let agenda = agenda
        let timers = TimerStore(defaults: ForgetfulDefaults())
        let skills = Assistant.standardSkills(
            capturer: Screen(), whatsapp: { $0 ? "whatsapp opened" : "whatsapp checked" }, media: { "media \($0)" },
            launcher: Apps(), lister: FakeLister(apps: []), sampler: FakeUsageSampler(), quitter: Running(),
            memory: memory, timers: timers, agenda: agenda
        ).map { skill -> any Skill in
            // These would reach the real Core.
            switch skill {
            case is AgentPromptSkill:
                AgentPromptSkill { _, args in
                    guard case .text(let prompt)? = args["prompt"] else { return "" }
                    return "asked: \(prompt)"
                }
            case is TrashSkill: TrashSkill(connector: TrashCore())
            case is InstallSkill: InstallSkill(downloads: { nil }, install: { "install \($0)" })
            case is OpenAppSkill: OpenAppSkill(launcher: Apps(), terminal: { "terminal \($0 ?? "new")" })
            case is TimerSkill: TimerSkill(store: timers, locale: Locale(identifier: "en_GB"))
            case is AgendaSkill:
                AgendaSkill(store: agenda, now: { AgendaClock.now }, calendar: AgendaClock.calendar)
            default: skill
            }
        }
        let brain = model.map { Brain(connector: Model(action: $0)) }
        return Assistant(memory: memory, registry: SkillRegistry(skills: skills, brain: brain))
    }

    /// The reply, or for a reminder or a fact, what was kept. "-" when no skill took it.
    private func outcome(_ said: String) async -> String {
        let friday = assistant()
        let reply = await friday.submit(said) ?? ""
        if let title = agenda.added.last?.title { return "reminder: \(title)" }
        if let event = agenda.stored.last?.title { return "event: \(event)" }
        if let fact = friday.memory.facts().last { return "fact: \(fact)" }
        if reply.hasPrefix("Command not recognised") { return "-" }
        for (start, short) in [("It is ", "time"), ("Today is ", "date"), ("Timer set for ", "timer")]
        where reply.hasPrefix(start) {
            return start == "Timer set for "
                ? "timer \(reply.dropFirst(start.count).prefix { $0 != "." && $0 != ":" })"
                : short + (short == "time" && reply.contains("Today is") ? " date" : "")
        }
        return reply
    }

    nonisolated static let apps: [(String, String)] = [
        ("open Safari", "Opened Safari."), ("Right, open Safari.", "Opened Safari."),
        ("Okay so, can you open Safari for me please?", "Opened Safari."), ("hey Friday open Safari", "Opened Safari."),
        ("Um, open Safari", "Opened Safari."), ("Could you please open Safari now", "Opened Safari."),
        ("I want you to open Safari", "Opened Safari."), ("open up Safari", "Opened Safari."),
        ("open open Safari", "Opened Safari."), ("can you can you open Safari", "Opened Safari."),
        ("I said open Safari!", "Opened Safari."), ("Thanks. Open Safari.", "Opened Safari."),
        ("Open Safari, Friday.", "Opened Safari."), ("Open Safari. I need to check something.", "Opened Safari."),
        ("open Safari, no, open Notes", "Opened Notes."), ("Open Safari. Sorry, Notes.", "Opened Notes."),
        ("open Safari, no wait, actually Notes", "Opened Notes."), ("launch the Notes app please", "Opened Notes."),
        ("open The Unarchiver", "Opened The Unarchiver."),
        ("please open the Unarchiver app", "Opened The Unarchiver."),
        ("open A Better Finder Rename", "Opened A Better Finder Rename."),
        ("open My Tunes for me", "Opened My Tunes."), ("open New York Times", "Opened New York Times."),
        ("open the New York Times app", "Opened New York Times."), ("open Windows App", "Opened Windows App."),
        ("open No Man's Sky", "Opened No Man's Sky."), ("open the door", "No app named \"door\" is installed."),
        ("open a new window", "-"), ("open a new tab please", "-"), ("open code", "terminal opencode"),
        ("Okay, open code now please", "terminal opencode"), ("run codex", "terminal codex"),
        ("can you use claude code", "terminal claude-code"), ("open a new terminal window", "terminal new"),
        ("run code", "-"), ("run the code", "-"), ("use codex to fix it", "-"), ("don't open code", "-"),
        ("Write this down, open code", "-"), ("How do I leave it, open code?", "-"), ("I left the door open", "-"),
    ]

    nonisolated static let time: [(String, String)] = [
        ("what time is it", "time"), ("What time is it right now?", "time"), ("Hey Friday, what's the time?", "time"),
        ("What’s the time, Friday?", "time"), ("what what time is it", "time"),
        ("do you know what time it is", "time"), ("can you tell me the time please", "time"),
        ("I'm late. What time is it?", "time"), ("the time please", "time"), ("Time?", "time"),
        ("what's the date today", "date"), ("What day is it today?", "date"), ("so what's today's date", "date"),
        ("today", "date"), ("what's the time and date", "time date"), ("what time is my exam", "-"),
        ("What day is my exam?", "-"), ("I had a great time", "-"), ("today was awful", "-"),
        ("what time is it in Tokyo", "-"), ("what's the date tomorrow", "-"), ("it's time to go", "-"),
        ("how much screen time today", "-"), ("save the date", "-"), ("is it time", "-"),
    ]

    nonisolated static let agendaAndTimers: [(String, String)] = [
        ("remind me to pay today at 6pm", "reminder: pay"),
        ("Okay, can you remind me to call the bank tomorrow at 6 pm please?", "reminder: call the bank"),
        ("remind me remind me to call the bank tomorrow at 6 pm", "reminder: call the bank"),
        ("remind me to say thank you tomorrow at 9 am", "reminder: say thank you"),
        ("hey Friday add dentist tomorrow at 4pm", "event: dentist"),
        ("Right, what's on my calendar today?", "Nothing on your calendar today."),
        ("So what's on my calendar today please", "Nothing on your calendar today."),
        ("set a timer for 10 minutes", "timer 10 minutes"), ("So, set a timer for 10 minutes.", "timer 10 minutes"),
        ("Right, can you set a 5 minute timer for me please", "timer 5 minutes"),
        ("um start a timer for ten minutes now", "timer 10 minutes"),
        ("set set a timer for 10 minutes", "timer 10 minutes"),
        ("okay, how long is left?", "No timers are running."), ("cancel the timer please", "No timers are running."),
        ("Well, stop the timer", "No timers are running."),
    ]

    nonisolated static let others: [(String, String)] = [
        ("take a screenshot", "Could not capture the screen: screenshot"),
        ("okay take a screenshot for me please", "Could not capture the screen: screenshot"),
        ("Right, take a screenshot right now", "Could not capture the screen: screenshot"),
        ("open the snipping tool", "Could not capture the screen: snip"),
        ("don't take a screenshot", "-"), ("check WhatsApp", "whatsapp checked"),
        ("Can you check my WhatsApp please?", "whatsapp checked"), ("any messages for me?", "whatsapp checked"),
        ("so who messaged me", "whatsapp checked"), ("yes, open WhatsApp", "whatsapp opened"),
        ("pause the music", "media playPause"), ("Can you pause the music for me", "media playPause"),
        ("play", "media playPause"), ("Okay, next song please.", "media next"), ("skip this song", "media next"),
        ("What’s playing right now?", "media nowPlaying"), ("now playing", "media nowPlaying"),
        ("and what song is this", "media nowPlaying"), ("previous song please", "media previous"),
        ("the previous question", "-"), ("what's next on the list", "-"),
        ("hey, what's running right now", "No apps are open."), ("which apps are open?", "No apps are open."),
        ("so what's using my Mac", "Could not read app usage right now."),
        ("What’s slowing down my Mac, please?", "Could not read app usage right now."),
        ("okay what can I install", "I cannot find your Downloads folder."), ("install Notion", "install Notion"),
        ("Can you install Notion for me please", "install Notion"), ("install the updates", "-"),
        ("install ffmpeg with homebrew", "-"), ("I want to install Notion", "-"),
    ]

    nonisolated static let memory: [(String, String)] = [
        ("remember my lab is in block C", "fact: my lab is in block C"),
        ("Hey Friday, remember that my lab is in block C.", "fact: my lab is in block C"),
        ("Remember, my lab is in block C", "fact: my lab is in block C"),
        ("Okay so can you remember my exam is today", "fact: my exam is today"),
        ("remember that the notes are for me", "fact: the notes are for me"),
        ("remember thatched roofs burn", "fact: thatched roofs burn"),
        ("remember open code is on the laptop", "fact: open code is on the laptop"),
        ("Remember the exam. Today.", "fact: the exam. Today"), ("remember to close Spotify", "fact: to close Spotify"),
        ("can you remember what I said", "-"), ("remembering things is hard", "-"),
        ("so what do you remember about me?", Persona.memoryEmpty),
        ("add to memory please", Persona.rememberWhat),
    ]

    nonisolated static let prompts: [(String, String)] = [
        ("ask Claude to open Safari today", "asked: open Safari today"),
        ("Right, ask Claude to write a thank you note for me", "asked: write a thank you note for me"),
        ("Can you ask Claude what time my exam is", "asked: what time my exam is"),
        ("hey Friday, tell Claude to empty the trash", "asked: empty the trash"),
        ("okay ask Claude", "What should I ask Claude?"), ("ask Claudia to call", "-"),
    ]

    /// A polite opener is fine. Anything else and nothing is erased or quit.
    nonisolated static let destructive: [(String, String)] = [
        ("empty the trash for good", "Trash emptied"), ("Can you empty the trash for good?", "Trash emptied"),
        ("empty the trash", "Trash counted"), ("okay, empty the trash please", "Trash counted"),
        ("empty the trash for good please", "-"), ("empty the trash for good now", "-"),
        ("empty the the trash for good", "-"), ("I want to empty the trash for good", "-"),
        ("don't empty the trash for good", "-"), ("should I empty the trash", "-"),
        ("forget everything", Persona.memoryWiped), ("Friday, please wipe memory.", Persona.memoryWiped),
        ("No, forget everything.", "-"), ("just forget everything", "-"), ("So, just forget everything", "-"),
        ("actually forget everything", "-"), ("wipe wipe memory", "-"), ("wipe memory now", "-"),
        ("forget everything I said", "-"),
        ("open Safari, no, wipe memory", "No app named \"wipe memory\" is installed."),
        ("close Spotify", "Closed Spotify."), ("Okay, can you close Spotify for me please?", "Closed Spotify."),
        ("quit Safari now", "Closed Safari."), ("quit out of Safari", "To quit it, say \"close Safari\"."),
        ("close the Notes app", "To quit it, say \"close Notes\"."),
        ("leave Spotify", "-"), ("quit", "-"), ("quit now", "-"), ("close it", "Specify an app to close."),
        ("close ex", "ex is not running."), ("close Friday", "I won't close Friday."),
        ("close the Finder", "the Finder is not running."), ("close to finishing my essay", "-"),
        ("close Spotify, I mean Safari", "Spotify, I mean Safari is not running."),
        ("don't close Spotify", "-"), ("I quit Spotify", "-"), ("close close Spotify", "close Spotify is not running."),
    ]

    @Test(arguments: apps + time + agendaAndTimers) func opensAsksAndPlans(said: String, expected: String) async {
        #expect(await outcome(said) == expected, "\(said)")
    }

    @Test(arguments: others + memory + prompts + destructive) func doesTheRest(said: String, expected: String) async {
        #expect(await outcome(said) == expected, "\(said)")
    }

    @Test func theTableIsLarge() {
        let all = Self.apps + Self.time + Self.agendaAndTimers + Self.others + Self.memory + Self.prompts
        #expect(all.count + Self.destructive.count >= 120)
    }

    // MARK: - After a question

    /// After "Ask Claude" has asked what to ask.
    @Test(arguments: [
        ("open the login page and fix the button", "asked: open the login page and fix the button"),
        ("close the open issues that are already fixed", "asked: close the open issues that are already fixed"),
        ("what time is my exam today", "asked: what time is my exam today"),
        ("Please write a plan for today", "asked: Please write a plan for today"),
        ("the last thing I asked", "asked: tidy my desk"), ("Um, the last thing I asked.", "asked: tidy my desk"),
        ("what I just said", "asked: tidy my desk"), ("the same question as before", "asked: tidy my desk"),
        ("the thing about the desk", "asked: the thing about the desk"),
        ("what I asked my teacher", "asked: what I asked my teacher"),
        ("open Safari", "Opened Safari."), ("no, open Safari", "Opened Safari."), ("What time is it?", "time"),
        ("close Spotify", "Closed Spotify."), ("No. Never mind.", "All right."), ("no thank you", "All right."),
    ])
    func answersThePromptQuestion(said: String, expected: String) async {
        let friday = assistant()
        await friday.submit("tidy my desk")
        #expect(await friday.submit("okay, ask Claude") == "What should I ask Claude?")
        let reply = await friday.submit(said) ?? ""
        #expect((expected == "time" ? reply.hasPrefix("It is ") : reply == expected), "\(said): \(reply)")
    }

    /// After "Should I ask Claude?"
    @Test(arguments: [
        ("yes", true), ("Yes. Please.", true), ("yeah sure", true), ("Yes, go for it.", true), ("please do", true),
        ("yes, ask him", true), ("okay, do that please", true), ("of course", true), ("no", false), ("Nope.", false),
        ("No, don’t.", false), ("not now", false), ("no, open Safari", false), ("yes, open Safari", false),
        ("thanks", false), ("yes I had a great day", false),
    ])
    func answersTheOffer(said: String, asks: Bool) async {
        let friday = assistant(model: #""skill":"web_search","args":{}"#)
        #expect(await friday.submit("latest news about Rust") == Persona.offerInsteadOfSearch)
        let reply = await friday.submit(said) ?? ""
        #expect((reply == "asked: latest news about Rust") == asks, "\(said): \(reply)")
        if said.contains("Safari") { #expect(reply == "Opened Safari.") }
    }

    @Test func aFactMayBeginLikeACommand() async {
        for fact in ["Open code is my favourite tool", "Today is my birthday", "The time is always short"] {
            let friday = assistant()
            await friday.submit("add to memory")
            #expect(await friday.submit(fact) == Persona.memorySaved, "\(fact)")
            #expect(friday.memory.facts() == [fact])
        }
    }

    @Test func pointingBackWorksInOneSentence() async {
        let friday = assistant()
        await friday.submit("tidy my desk")
        #expect(await friday.submit("Okay, ask Claude the last thing I asked.") == "asked: tidy my desk")
        #expect(await assistant().submit("ask Claude what I just said") == "asked: what I just said")
    }

    @Test func theModelCannotPickAnAppToQuit() async {
        let quitSpotify = #""skill":"quit_app","args":{"app":"Spotify"}"#
        #expect(await assistant(model: quitSpotify).submit("leave Spotify") == "Closed Spotify.")
        #expect(await assistant(model: quitSpotify).submit("it is too loud in here") == Persona.offerToAskClaude)
    }
}
