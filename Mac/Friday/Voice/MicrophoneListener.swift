// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

@preconcurrency import AVFoundation

/// Listens through the microphone, one turn at a time. Audio goes straight to
/// the engine in memory and is never written anywhere.
@MainActor
final class MicrophoneListener: SpeechListening {
    private let engine: any SpeechTranscribing
    private let microphone: any AudioCapturing
    private let language: @MainActor () -> SpokenLanguage
    private var session: TranscriptionSession?
    /// Counts turns, so one that was stopped while it was still opening never opens the microphone.
    private var turn = 0

    init(
        engine: any SpeechTranscribing = AppleTranscriber(), microphone: any AudioCapturing = Microphone(),
        language: @escaping @MainActor () -> SpokenLanguage = { .current() }
    ) {
        self.engine = engine
        self.microphone = microphone
        self.language = language
    }

    func listen() async throws -> AsyncThrowingStream<Heard, any Error> {
        stop()
        let mine = turn
        let language = language()
        switch await engine.readiness(for: language) {
        case .ready: break
        case .needsDownload:
            throw ListeningProblem(
                message: String(
                    localized: "The \(language.name) speech model is not on this Mac yet. Get it in Settings, Voice."))
        case .unsupported:
            throw ListeningProblem(message: String(localized: "This Mac cannot understand \(language.name) offline."))
        }
        guard await microphone.isAllowed() else {
            throw ListeningProblem(
                message: String(
                    localized:
                        "I may not use the microphone. Allow it in System Settings, Privacy and Security, Microphone."))
        }
        let session = try await engine.start(language)
        guard mine == turn, !Task.isCancelled else {
            session.cancel()
            throw CancellationError()
        }
        let (problems, reportProblem) = AsyncStream.makeStream(of: ListeningProblem.self)
        do {
            try open(session, turn: mine, retries: 3, problems: reportProblem)
        } catch {
            session.cancel()
            throw ListeningProblem(message: String(localized: "I cannot find a microphone."))
        }
        self.session = session
        return Self.turns(of: session.transcripts, problems: problems) { [weak self] in
            Task { @MainActor in
                // A later turn may already be open; leave that one alone.
                if let self, self.turn == mine { self.stop() }
            }
        }
    }

    /// Opens the microphone, and opens it again if it changes mid-turn. That is
    /// normal: Bluetooth headphones switch modes the moment their microphone is used.
    private func open(
        _ session: TranscriptionSession, turn mine: Int, retries: Int,
        problems: AsyncStream<ListeningProblem>.Continuation
    ) throws {
        try microphone.open(format: session.format, feed: session.feed) { [weak self] in
            Task { @MainActor in
                try? await Task.sleep(for: .milliseconds(200))
                guard let self, self.turn == mine else { return }
                do {
                    guard retries > 0 else { throw CancellationError() }
                    try self.open(session, turn: mine, retries: retries - 1, problems: problems)
                } catch {
                    problems.yield(ListeningProblem(message: String(localized: "The microphone stopped working.")))
                }
            }
        }
    }

    func stop() {
        turn += 1
        microphone.close()
        session?.cancel()
        session = nil
    }

    /// Turns raw words into "still talking" and "finished", using the clock to notice pauses.
    nonisolated static func turns(
        of transcripts: AsyncThrowingStream<Transcript, any Error>,
        problems: AsyncStream<ListeningProblem>,
        now: @escaping @Sendable () -> TimeInterval = { ProcessInfo.processInfo.systemUptime },
        onEnd: @escaping @Sendable () -> Void
    ) -> AsyncThrowingStream<Heard, any Error> {
        enum Input: Sendable {
            case words(Transcript)
            case problem(ListeningProblem)
            case tick
            case ended
        }
        return AsyncThrowingStream { continuation in
            let work = Task {
                await withThrowingTaskGroup(of: Void.self) { group in
                    let (inputs, input) = AsyncThrowingStream.makeStream(of: Input.self)
                    group.addTask {
                        do {
                            for try await transcript in transcripts { input.yield(.words(transcript)) }
                            input.yield(.ended)
                        } catch {
                            input.finish(throwing: error)
                        }
                    }
                    group.addTask { for await problem in problems { input.yield(.problem(problem)) } }
                    group.addTask {
                        while true {
                            try await Task.sleep(for: .milliseconds(100))
                            input.yield(.tick)
                        }
                    }
                    do {
                        var collector = UtteranceCollector(startedAt: now())
                        listening: for try await input in inputs {
                            switch input {
                            case .words(let transcript):
                                if collector.add(transcript, at: now()) { continuation.yield(.partial(collector.text)) }
                            case .problem(let problem): throw problem
                            case .tick:
                                switch collector.verdict(at: now()) {
                                case .keepListening: break
                                case .nothingSaid: break listening
                                case .finished(let text):
                                    continuation.yield(.finished(text))
                                    break listening
                                }
                            case .ended:
                                if !collector.text.isEmpty { continuation.yield(.finished(collector.text)) }
                                break listening
                            }
                        }
                        continuation.finish()
                    } catch {
                        continuation.finish(throwing: error)
                    }
                    group.cancelAll()
                }
            }
            continuation.onTermination = { _ in
                work.cancel()
                onEnd()
            }
        }
    }
}

/// The microphone, or a stand-in for tests.
@MainActor
protocol AudioCapturing: AnyObject {
    /// Asks for permission the first time.
    func isAllowed() async -> Bool
    func open(
        format: AVAudioFormat, feed: @escaping @Sendable (AVAudioPCMBuffer) -> Void,
        onInterruption: @escaping @Sendable () -> Void
    ) throws
    func close()
}

@MainActor
final class Microphone: AudioCapturing {
    private struct Unavailable: Error {}

    private var engine: AVAudioEngine?
    private var observer: (any NSObjectProtocol)?

    func isAllowed() async -> Bool { await AVAudioApplication.requestRecordPermission() }

    func open(
        format: AVAudioFormat, feed: @escaping @Sendable (AVAudioPCMBuffer) -> Void,
        onInterruption: @escaping @Sendable () -> Void
    ) throws {
        close()
        // A new engine each turn follows whichever microphone is chosen now.
        let engine = AVAudioEngine()
        let input = engine.inputNode
        let natural = input.outputFormat(forBus: 0)
        guard natural.sampleRate > 0, natural.channelCount > 0,
            let converter = BufferConverter(from: natural, to: format)
        else { throw Unavailable() }
        input.installTap(
            onBus: 0, bufferSize: 4096, format: natural, block: Self.tap(converter: converter, feed: feed))
        engine.prepare()
        do {
            try engine.start()
        } catch {
            input.removeTap(onBus: 0)
            throw error
        }
        observer = NotificationCenter.default.addObserver(
            forName: .AVAudioEngineConfigurationChange, object: engine, queue: nil
        ) { _ in onInterruption() }
        self.engine = engine
    }

    func close() {
        if let observer { NotificationCenter.default.removeObserver(observer) }
        observer = nil
        engine?.inputNode.removeTap(onBus: 0)
        engine?.stop()
        engine = nil
    }

    /// Made outside the main actor, because the audio system calls it on its own thread.
    private nonisolated static func tap(
        converter: BufferConverter, feed: @escaping @Sendable (AVAudioPCMBuffer) -> Void
    ) -> AVAudioNodeTapBlock {
        { buffer, _ in
            if let converted = converter.convert(buffer) { feed(converted) }
        }
    }
}

/// Converts microphone audio to what the engine wants (usually 16 kHz mono).
final class BufferConverter: @unchecked Sendable {
    // @unchecked: used by one audio thread at a time, in order.
    private let converter: AVAudioConverter
    private let format: AVAudioFormat

    init?(from source: AVAudioFormat, to format: AVAudioFormat) {
        guard let converter = AVAudioConverter(from: source, to: format) else { return nil }
        // Start at once instead of waiting for extra samples to smooth the first ones.
        converter.primeMethod = .none
        self.converter = converter
        self.format = format
    }

    func convert(_ buffer: AVAudioPCMBuffer) -> AVAudioPCMBuffer? {
        let ratio = format.sampleRate / buffer.format.sampleRate
        let capacity = AVAudioFrameCount((Double(buffer.frameLength) * ratio).rounded(.up)) + 16
        guard let output = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: capacity) else { return nil }
        let source = OneBuffer(buffer)
        var error: NSError?
        let status = converter.convert(to: output, error: &error) { _, status in
            guard let next = source.take() else {
                status.pointee = .noDataNow
                return nil
            }
            status.pointee = .haveData
            return next
        }
        return status == .error || output.frameLength == 0 ? nil : output
    }

    /// Hands one buffer to the converter exactly once.
    private final class OneBuffer: @unchecked Sendable {
        // @unchecked: the converter calls back synchronously, inside `convert`.
        private var buffer: AVAudioPCMBuffer?
        init(_ buffer: AVAudioPCMBuffer) { self.buffer = buffer }
        func take() -> AVAudioPCMBuffer? {
            defer { buffer = nil }
            return buffer
        }
    }
}
