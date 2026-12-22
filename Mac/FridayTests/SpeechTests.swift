// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

@preconcurrency import AVFoundation
import Testing

@testable import Friday

struct UtteranceCollectorTests {
    @Test func aPauseEndsTheTurn() {
        var c = UtteranceCollector(startedAt: 0)
        let changes = [
            c.add(.init(text: "What", isFinal: false), at: 1), c.add(.init(text: "What time", isFinal: false), at: 1.5),
        ]
        #expect(changes == [true, true])
        #expect(c.verdict(at: 2) == .keepListening)
        #expect(c.verdict(at: 2.7) == .finished("What time"))
    }

    @Test func twoSentencesInOneBreathAreOneTurn() {
        var c = UtteranceCollector(startedAt: 0)
        for (text, isFinal, time) in [
            ("What time is it?", true, 1.0), (" Open", false, 1.5), (" Open Safari.", true, 2.0),
        ] {
            _ = c.add(.init(text: text, isFinal: isFinal), at: time)
        }
        #expect(c.verdict(at: 3.2) == .finished("What time is it? Open Safari."))
    }

    @Test func repeatsDoNotExtendTheTurn() {
        var c = UtteranceCollector(startedAt: 0)
        _ = c.add(.init(text: "Stop", isFinal: false), at: 1)
        let changed = c.add(.init(text: "Stop", isFinal: true), at: 2)
        #expect(!changed)
        #expect(c.verdict(at: 2.2) == .finished("Stop"))
    }

    @Test func longSilenceCloses() {
        let c = UtteranceCollector(startedAt: 0)
        #expect(c.verdict(at: 60) == .keepListening)
        #expect(c.verdict(at: 120) == .nothingSaid)
    }
}

struct SpokenLanguageTests {
    @Test func picksALocale() {
        #expect(SpokenLanguage.english.locale(for: Locale(identifier: "en-GB")).identifier == "en-GB")
        #expect(SpokenLanguage.english.locale(for: Locale(identifier: "hi-IN")).identifier == "en-IN")
        #expect(SpokenLanguage.hindi.locale(for: Locale(identifier: "en-US")).identifier == "hi-IN")
    }
}

private struct FakeEngine: SpeechTranscribing {
    var state = SpeechReadiness.ready
    var transcripts: [Transcript] = []

    func readiness(for language: SpokenLanguage) async -> SpeechReadiness { state }
    func install(_ language: SpokenLanguage) async throws {}
    func start(_ language: SpokenLanguage) async throws -> TranscriptionSession {
        let (stream, continuation) = AsyncThrowingStream.makeStream(of: Transcript.self)
        transcripts.forEach { continuation.yield($0) }
        return TranscriptionSession(
            format: AVAudioFormat(standardFormatWithSampleRate: 16_000, channels: 1)!, feed: { _ in },
            transcripts: stream, finish: { continuation.finish() }, cancel: { continuation.finish() })
    }
}

@MainActor
private final class FakeMicrophone: AudioCapturing {
    var allowed = true
    var isOpen = false
    var opened = 0
    /// How many times it can be opened before it is gone.
    var supply = Int.max
    /// Called while permission is being asked.
    var whileAsking: () -> Void = {}
    private var interrupt: () -> Void = {}

    func isAllowed() async -> Bool {
        whileAsking()
        return allowed
    }
    func open(
        format: AVAudioFormat, feed: @escaping @Sendable (AVAudioPCMBuffer) -> Void,
        onInterruption: @escaping @Sendable () -> Void
    ) throws {
        guard opened < supply else { throw ListeningProblem(message: "gone") }
        opened += 1
        isOpen = true
        interrupt = onInterruption
    }
    func close() { isOpen = false }
    func unplug() { interrupt() }
}

@MainActor
struct MicrophoneListenerTests {
    @Test func hearsATurnThenClosesTheMicrophone() async throws {
        let microphone = FakeMicrophone()
        let engine = FakeEngine(transcripts: [
            .init(text: "open", isFinal: false), .init(text: "open Mail", isFinal: true),
        ])
        let listener = MicrophoneListener(engine: engine, microphone: microphone, language: { .english })
        var heard: [Heard] = []
        let turn = try await listener.listen()
        #expect(microphone.isOpen)
        for try await item in turn { heard.append(item) }
        #expect(heard == [.partial("open"), .partial("open Mail"), .finished("open Mail")])
        for _ in 0..<100 where microphone.isOpen { try await Task.sleep(for: .milliseconds(5)) }
        #expect(!microphone.isOpen)
    }

    @Test func withoutPermissionItSaysWhereToAllowIt() async {
        let microphone = FakeMicrophone()
        microphone.allowed = false
        let listener = MicrophoneListener(engine: FakeEngine(), microphone: microphone, language: { .english })
        await #expect(throws: ListeningProblem.self) { _ = try await listener.listen() }
        #expect(!microphone.isOpen)
    }

    @Test(arguments: [SpeechReadiness.needsDownload, .unsupported])
    func neverListensWithoutAModelOnThisMac(state: SpeechReadiness) async {
        let microphone = FakeMicrophone()
        let listener = MicrophoneListener(
            engine: FakeEngine(state: state), microphone: microphone, language: { .hindi })
        await #expect(throws: ListeningProblem.self) { _ = try await listener.listen() }
        #expect(!microphone.isOpen)
    }

    @Test func stoppingWhilePermissionIsAskedKeepsTheMicrophoneClosed() async {
        let microphone = FakeMicrophone()
        let listener = MicrophoneListener(engine: FakeEngine(), microphone: microphone, language: { .english })
        microphone.whileAsking = { listener.stop() }
        await #expect(throws: CancellationError.self) { _ = try await listener.listen() }
        #expect(!microphone.isOpen)
    }

    @Test func aMicrophoneThatSwitchesModesIsOpenedAgain() async throws {
        let microphone = FakeMicrophone()
        let listener = MicrophoneListener(engine: FakeEngine(), microphone: microphone, language: { .english })
        let turn = try await listener.listen()
        microphone.unplug()
        for _ in 0..<200 where microphone.opened < 2 { try await Task.sleep(for: .milliseconds(5)) }
        #expect(microphone.opened == 2)
        #expect(microphone.isOpen)
        listener.stop()
        _ = turn
    }

    @Test func aMissingMicrophoneEndsTheTurn() async throws {
        let microphone = FakeMicrophone()
        microphone.supply = 1
        let listener = MicrophoneListener(engine: FakeEngine(), microphone: microphone, language: { .english })
        let turn = try await listener.listen()
        microphone.unplug()
        await #expect(throws: ListeningProblem.self) { for try await _ in turn {} }
    }
}

/// Apple's real engine, inside Friday's sandbox, fed with a synthetic voice.
/// No microphone, no speaker, no permission. Skipped where macOS has no English model.
struct AppleTranscriberTests {
    @Test(.enabled { await AppleTranscriber().readiness(for: .english) == .ready }, .timeLimit(.minutes(1)))
    func understandsASpokenSentence() async throws {
        let session = try await AppleTranscriber().start(.english)
        let fed = try await feedVoice("What time is it?", into: session)
        try #require(fed > 0)
        session.finish()
        var collector = UtteranceCollector(startedAt: 0)
        for try await transcript in session.transcripts { _ = collector.add(transcript, at: 0) }
        #expect(collector.text.lowercased().contains("what time is it"))
    }

    /// Synthesises `text` into memory and feeds it through the microphone's converter. Returns the buffer count.
    @MainActor private func feedVoice(_ text: String, into session: TranscriptionSession) async throws -> Int {
        let synthesizer = AVSpeechSynthesizer()
        let utterance = AVSpeechUtterance(string: text)
        utterance.voice = AVSpeechSynthesisVoice(language: "en-US")
        let (buffers, continuation) = AsyncStream.makeStream(of: AVAudioPCMBuffer.self)
        synthesizer.write(utterance, toBufferCallback: Self.collect(into: continuation))
        var converter: BufferConverter?
        var count = 0
        for await buffer in buffers {
            if converter == nil { converter = BufferConverter(from: buffer.format, to: session.format) }
            if let converted = converter?.convert(buffer) {
                session.feed(converted)
                count += 1
            }
        }
        return count
    }

    private nonisolated static func collect(
        into continuation: AsyncStream<AVAudioPCMBuffer>.Continuation
    ) -> AVSpeechSynthesizer.BufferCallback {
        { buffer in
            // A buffer with no real audio (0 or 1 frames, depending on the macOS version) marks the end.
            guard let pcm = buffer as? AVAudioPCMBuffer, pcm.frameLength > 1 else { return continuation.finish() }
            continuation.yield(pcm)
        }
    }
}
