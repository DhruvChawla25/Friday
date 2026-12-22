// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Testing

@testable import Friday

/// Lets `#expect` call the mutating methods.
private final class Box<Value> {
    var value: Value
    init(_ value: Value) { self.value = value }
}

extension Box where Value == TapDetector {
    var isCurious: Bool { value.isCurious }
    func feed(_ reading: TapDetector.Reading) -> Bool { value.feed(reading) }
}

extension Box where Value == Conversation {
    var phase: Conversation.Phase { value.phase }
    var caption: String { value.caption }
    var isOpen: Bool { value.isOpen }
    func handle(_ event: Conversation.Event, at time: TimeInterval) -> [Conversation.Effect] {
        value.handle(event, at: time)
    }
}

struct TapDetectorTests {
    /// Feeds presses given as (down, up, other-key counter at release); returns when it fired.
    private func fire(_ taps: [(Double, Double, UInt32)], needed: Int = 2) -> [Double] {
        let detector = Box(TapDetector())
        detector.value.tapsNeeded = needed
        var fired: [Double] = []
        for (down, up, others) in taps {
            _ = detector.feed(.init(isDown: false, otherKeys: 0, time: down - 0.01))
            #expect(!detector.feed(.init(isDown: true, otherKeys: 0, time: down)))
            if detector.feed(.init(isDown: false, otherKeys: others, time: up)) { fired.append(up) }
        }
        return fired
    }

    @Test func twoQuickTapsFire() { #expect(fire([(1, 1.1, 0), (1.3, 1.4, 0)]) == [1.4]) }
    @Test func oneTapDoesNot() { #expect(fire([(1, 1.1, 0)]).isEmpty) }
    @Test func slowTapsDoNot() { #expect(fire([(1, 1.1, 0), (1.6, 1.7, 0)]).isEmpty) }
    @Test func aLongPressDoesNot() { #expect(fire([(1, 1.1, 0), (1.3, 1.9, 0)]).isEmpty) }
    @Test func typingWithOptionDoesNot() { #expect(fire([(1, 1.1, 1), (1.3, 1.4, 1)]).isEmpty) }
    @Test func fourTapsAreTwoDoubleTaps() {
        #expect(fire([(1, 1.1, 0), (1.2, 1.3, 0), (1.4, 1.5, 0), (1.6, 1.7, 0)]) == [1.3, 1.7])
    }
    @Test func oneTapIsEnoughToStop() { #expect(fire([(1, 1.1, 0)], needed: 1) == [1.1]) }

    @Test func aKeyBetweenTheTapsBreaksThem() {
        let detector = Box(TapDetector())
        for (down, others, time) in [
            (true, UInt32(0), 1.0), (false, 0, 1.1), (false, 1, 1.15), (true, 1, 1.2), (false, 1, 1.3),
        ] {
            #expect(!detector.feed(.init(isDown: down, otherKeys: others, time: time)))
        }
    }

    @Test func looksCloserOnlyDuringATap() {
        let detector = Box(TapDetector())
        #expect(!detector.isCurious)
        _ = detector.feed(.init(isDown: true, otherKeys: 0, time: 1))
        #expect(detector.isCurious)
        _ = detector.feed(.init(isDown: false, otherKeys: 0, time: 1.1))
        #expect(detector.isCurious)
        _ = detector.feed(.init(isDown: false, otherKeys: 0, time: 2))
        #expect(!detector.isCurious)
    }
}

struct ConversationTests {
    /// Runs events one second apart and returns the last one's effects.
    private func run(_ events: [Conversation.Event]) -> (Conversation, [Conversation.Effect]) {
        var conversation = Conversation()
        var effects: [Conversation.Effect] = []
        for (time, event) in events.enumerated() { effects = conversation.handle(event, at: Double(time)) }
        return (conversation, effects)
    }

    @Test func aWholeTurn() {
        let c = Box(Conversation())
        #expect(c.handle(.toggled, at: 0) == [.show, .say(Conversation.greeting)])
        #expect(c.handle(.finishedSpeaking, at: 1) == [.listen])
        #expect(c.handle(.hearing("what"), at: 2).isEmpty)
        #expect(c.caption == "what")
        // The microphone closes before anything is said back.
        #expect(c.handle(.said("what time is it"), at: 3) == [.stopListening, .run("what time is it")])
        #expect(c.phase == .thinking)
        #expect(c.handle(.replied("It's 5."), at: 4) == [.say("It's 5.")])
        #expect(c.handle(.finishedSpeaking, at: 5) == [.listen])
        #expect(c.handle(.toggled, at: 6) == [.stopListening, .stopSpeaking, .hide])
        #expect(!c.isOpen)
    }

    @Test(arguments: [
        [Conversation.Event.toggled], [.toggled, .finishedSpeaking], [.toggled, .finishedSpeaking, .said("x")],
        [.toggled, .finishedSpeaking, .said("x"), .replied("y")],
    ])
    func theKeyEndsItInEveryPhase(events: [Conversation.Event]) {
        let (conversation, effects) = run(events + [.toggled])
        #expect(!conversation.isOpen)
        #expect(effects.last == .hide)
    }

    @Test func aThirdTapDoesNotCloseItAtOnce() {
        let c = Box(Conversation())
        _ = c.handle(.toggled, at: 0)
        #expect(c.handle(.toggled, at: 0.3).isEmpty)
        #expect(c.isOpen)
    }

    @Test func itNeverHearsItself() {
        let (conversation, effects) = run([.toggled, .said("go ahead")])
        #expect(effects.isEmpty)
        #expect(conversation.phase == .speaking(thenEnds: false))
    }

    @Test func problemsAreSaidAndThenItCloses() {
        let (_, effects) = run([.toggled, .finishedSpeaking, .failed("No microphone.")])
        #expect(effects == [.stopListening, .say("No microphone.")])
        #expect(!run([.toggled, .finishedSpeaking, .failed("No microphone."), .finishedSpeaking]).0.isOpen)
    }

    @Test func silenceClosesTheMicrophone() {
        #expect(!run([.toggled, .finishedSpeaking, .quiet]).0.isOpen)
    }

    @Test(arguments: ["Goodbye.", "that's all", "अलविदा"])
    func goodbyeEndsIt(words: String) {
        let (conversation, _) = run([.toggled, .finishedSpeaking, .said(words)])
        #expect(conversation.phase == .speaking(thenEnds: true))
    }

    @Test func lateNewsAfterTheEndIsIgnored() {
        let (conversation, effects) = run([.toggled, .toggled, .replied("late"), .finishedSpeaking])
        #expect(effects.isEmpty)
        #expect(!conversation.isOpen)
    }

    @Test func listsAreNotReadAloud() {
        #expect(
            Conversation.spokenForm(of: Persona.unrecognised(examples: ["open Safari"]))
                == "Command not recognised. The list is in the dashboard.")
        #expect(Conversation.spokenForm(of: "Opening Safari.") == "Opening Safari.")
    }
}

@MainActor
private final class FakeParts: SpeechListening, ConversationSpeaking, ConversationController.Stage {
    var log: [String] = []
    /// One entry per turn; when they run out, the listener waits for ever.
    var turns: [[Heard]] = []
    var problem: ListeningProblem?

    func listen() async throws -> AsyncThrowingStream<Heard, any Error> {
        log.append("listen")
        if let problem { throw problem }
        let turn = turns.isEmpty ? nil : turns.removeFirst()
        return AsyncThrowingStream { continuation in
            guard let turn else { return }
            turn.forEach { continuation.yield($0) }
            continuation.finish()
        }
    }
    func stop() { log.append("mic off") }
    func say(_ text: String) async { log.append("say \(text)") }
    func stopSpeaking() {}
    func show(_ controller: ConversationController) { log.append("show") }
    func hide() { log.append("hide") }
}

@MainActor
struct ConversationControllerTests {
    private func waitUntil(_ condition: () -> Bool) async {
        for _ in 0..<200 where !condition() { try? await Task.sleep(for: .milliseconds(5)) }
    }

    @Test func talksBackAndForthUntilStopped() async {
        let parts = FakeParts()
        parts.turns = [[.partial("hel"), .finished("hello")]]
        let time = Box(0.0)
        let controller = ConversationController(
            listener: parts, speaker: parts, stage: parts, now: { time.value }, respond: { "You said \($0)." })
        controller.toggle()
        await waitUntil { parts.log.filter { $0 == "listen" }.count == 2 }
        #expect(
            parts.log == ["show", "say \(Conversation.greeting)", "listen", "mic off", "say You said hello.", "listen"])
        time.value = 10
        controller.toggle()
        #expect(parts.log.suffix(2) == ["mic off", "hide"])
        #expect(!controller.isOpen)
    }

    @Test func aMisheardNameIsPutRightBeforeItRuns() async {
        let parts = FakeParts()
        parts.turns = [[.partial("open clot"), .finished("open clot code")]]
        var submitted: [String] = []
        let controller = ConversationController(
            listener: parts, speaker: parts, stage: parts,
            respond: {
                submitted.append($0)
                return nil
            })
        controller.toggle()
        await waitUntil { !submitted.isEmpty }
        #expect(submitted == ["open Claude Code"])
    }

    @Test func endingWhileACommandRunsStaysQuiet() async {
        let parts = FakeParts()
        parts.turns = [[.finished("slow")]]
        let time = Box(0.0)
        var finish: CheckedContinuation<Void, Never>?
        let controller = ConversationController(
            listener: parts, speaker: parts, stage: parts, now: { time.value },
            respond: { _ in
                await withCheckedContinuation { finish = $0 }
                return "done"
            })
        controller.toggle()
        await waitUntil { finish != nil }
        time.value = 10
        controller.toggle()
        finish?.resume()
        try? await Task.sleep(for: .milliseconds(30))
        #expect(!parts.log.contains("say done"))
        #expect(parts.log.last == "hide")
    }

    @Test func aProblemIsSpokenThenItCloses() async {
        let parts = FakeParts()
        parts.problem = ListeningProblem(message: "No microphone.")
        let controller = ConversationController(listener: parts, speaker: parts, stage: parts, respond: { _ in nil })
        controller.toggle()
        await waitUntil { parts.log.last == "hide" }
        #expect(parts.log.contains("say No microphone."))
    }
}
