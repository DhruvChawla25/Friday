// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

@preconcurrency import AVFoundation

/// The language you speak to Friday in.
enum SpokenLanguage: String, CaseIterable, Identifiable, Sendable {
    case english = "en"
    case hindi = "hi"

    static let key = "spokenLanguage"

    static func current(_ defaults: UserDefaults = .standard) -> SpokenLanguage {
        defaults.string(forKey: key).flatMap(SpokenLanguage.init) ?? .english
    }

    var id: String { rawValue }

    var name: String {
        switch self {
        case .english: String(localized: "English")
        case .hindi: String(localized: "Hindi")
        }
    }

    /// Your own region's English when you use English, otherwise Indian English.
    func locale(for user: Locale = .current) -> Locale {
        switch self {
        case .english: user.language.languageCode == .english ? user : Locale(identifier: "en-IN")
        case .hindi: Locale(identifier: "hi-IN")
        }
    }
}

/// Whether a language can be understood on this Mac right now.
enum SpeechReadiness: Equatable, Sendable {
    case ready
    /// macOS can fetch the model, but only when you ask it to.
    case needsDownload
    case unsupported
}

/// Words the engine heard. A `isFinal` piece will not change any more; the
/// next piece follows it. Anything else replaces the previous unfinished piece.
struct Transcript: Equatable, Sendable {
    var text: String
    var isFinal: Bool
}

/// One running recognition: put audio in, get words out.
struct TranscriptionSession: Sendable {
    /// The audio format `feed` expects.
    let format: AVAudioFormat
    let feed: @Sendable (AVAudioPCMBuffer) -> Void
    let transcripts: AsyncThrowingStream<Transcript, any Error>
    /// No more audio: turn what is left into final words, then end `transcripts`.
    let finish: @Sendable () -> Void
    /// Stop at once and forget the audio.
    let cancel: @Sendable () -> Void
}

/// A speech engine that works entirely on this Mac. Apple's is the only one
/// today; WhisperKit could be another.
protocol SpeechTranscribing: Sendable {
    func readiness(for language: SpokenLanguage) async -> SpeechReadiness
    /// Asks for the language's model. Called only from the button in Settings.
    func install(_ language: SpokenLanguage) async throws
    func start(_ language: SpokenLanguage) async throws -> TranscriptionSession
}

/// Decides when you have finished a sentence. Pure: words and the clock come in.
///
/// The engine marks pieces final even between two sentences said in one breath,
/// so a turn ends only after a pause in which no words change.
struct UtteranceCollector {
    /// How long a pause ends your turn.
    static let pause: TimeInterval = 1.1
    /// With nothing said for this long, the microphone closes.
    static let patience: TimeInterval = 120

    enum Verdict: Equatable {
        case keepListening
        case finished(String)
        case nothingSaid
    }

    private var settled = ""
    private var unsettled = ""
    private var lastChange: TimeInterval

    init(startedAt time: TimeInterval) { lastChange = time }

    /// Everything heard so far.
    var text: String { Self.join(settled, unsettled) }

    /// Returns true when the words changed.
    mutating func add(_ transcript: Transcript, at time: TimeInterval) -> Bool {
        let before = text
        if transcript.isFinal {
            settled = Self.join(settled, transcript.text)
            unsettled = ""
        } else {
            unsettled = transcript.text
        }
        guard text != before else { return false }
        lastChange = time
        return true
    }

    func verdict(at time: TimeInterval) -> Verdict {
        let silence = time - lastChange
        if text.isEmpty { return silence >= Self.patience ? .nothingSaid : .keepListening }
        return silence >= Self.pause ? .finished(text) : .keepListening
    }

    private static func join(_ first: String, _ second: String) -> String {
        [first, second].map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }.joined(separator: " ")
    }
}
