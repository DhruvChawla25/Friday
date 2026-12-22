// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import AVFoundation

/// Where a command came from. Only voice commands get a spoken reply.
enum CommandSource: Sendable, Equatable {
    case typed
    case voice
    /// Spoken in a conversation, which says the reply itself so it knows when to listen again.
    case conversation
}

/// Something that can say a reply out loud.
@MainActor
protocol ReplySpeaking: AnyObject {
    func speak(_ reply: String, source: CommandSource)
}

/// Speaks Friday's replies in a calm, neutral system voice, on this Mac only.
///
/// Replies are spoken only when the command came by voice, never for typed ones.
@MainActor
final class Speaker: ReplySpeaking, ConversationSpeaking {
    static let enabledKey = "speakReplies"
    static let voiceKey = "speechVoice"
    static let rateKey = "speechRate"

    /// A touch slower than the system default, for a calm delivery.
    nonisolated static let defaultRate = 0.45
    nonisolated static let rateRange = 0.3...0.6

    private let defaults: UserDefaults
    private let synthesizer = AVSpeechSynthesizer()
    private let endings = SpeechEndings()
    /// The line `say` is waiting for.
    private var waiting: (id: ObjectIdentifier, continuation: CheckedContinuation<Void, Never>)?

    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        endings.onEnd = { [weak self] id in self?.ended(id) }
        synthesizer.delegate = endings
    }

    /// On by default: voice users expect an answer they can hear.
    var isEnabled: Bool { defaults.object(forKey: Self.enabledKey) as? Bool ?? true }

    var rate: Double { Self.clampedRate(defaults.object(forKey: Self.rateKey) as? Double) }

    /// The chosen voice identifier, or `nil` for the system voice.
    var voiceIdentifier: String? {
        guard let id = defaults.string(forKey: Self.voiceKey), !id.isEmpty else { return nil }
        return id
    }

    nonisolated static func shouldSpeak(_ reply: String, source: CommandSource, enabled: Bool) -> Bool {
        enabled && source == .voice && !reply.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    nonisolated static func clampedRate(_ rate: Double?) -> Double {
        guard let rate, rate.isFinite else { return defaultRate }
        return min(max(rate, rateRange.lowerBound), rateRange.upperBound)
    }

    func speak(_ reply: String, source: CommandSource) {
        guard Self.shouldSpeak(reply, source: source, enabled: isEnabled) else { return }
        start(reply)
    }

    /// Says `text` and returns when it is over or was stopped.
    /// With spoken replies switched off it stays silent, but leaves time to read.
    func say(_ text: String) async {
        guard Self.shouldSpeak(text, source: .voice, enabled: isEnabled) else {
            try? await Task.sleep(for: .seconds(1.5))
            return
        }
        let id = ObjectIdentifier(start(text))
        await withCheckedContinuation { continuation in
            waiting = (id, continuation)
            // Never leave a conversation hanging if macOS does not report the end.
            Task { [weak self] in
                try? await Task.sleep(for: .seconds(Self.longestDuration(of: text)))
                self?.ended(id)
            }
        }
    }

    func stopSpeaking() {
        synthesizer.stopSpeaking(at: .immediate)
        if let waiting { ended(waiting.id) }
    }

    /// Generous: slow speech is about ten characters a second.
    nonisolated static func longestDuration(of text: String) -> Double { 5 + Double(text.count) * 0.2 }

    private func ended(_ id: ObjectIdentifier) {
        guard let waiting, waiting.id == id else { return }
        self.waiting = nil
        waiting.continuation.resume()
    }

    @discardableResult
    private func start(_ reply: String) -> AVSpeechUtterance {
        stopSpeaking()
        let utterance = AVSpeechUtterance(string: reply)
        utterance.rate = Float(rate)
        // Flat delivery: neutral pitch, no emphasis.
        utterance.pitchMultiplier = 1
        utterance.voice =
            voiceIdentifier.flatMap(AVSpeechSynthesisVoice.init(identifier:))
            ?? AVSpeechSynthesisVoice(language: AVSpeechSynthesisVoice.currentLanguageCode())
        endings.current = utterance
        synthesizer.speak(utterance)
        return utterance
    }

    /// Installed voices for the Settings picker, sorted by name.
    static func availableVoices() -> [(id: String, name: String)] {
        AVSpeechSynthesisVoice.speechVoices()
            .filter { $0.voiceTraits.isDisjoint(with: .isNoveltyVoice) }
            .map { (id: $0.identifier, name: "\($0.name) (\($0.language))") }
            .sorted { $0.name < $1.name }
    }
}

/// Tells the speaker when a line is over. AVFoundation may call from any thread.
private final class SpeechEndings: NSObject, AVSpeechSynthesizerDelegate {
    @MainActor var onEnd: ((ObjectIdentifier) -> Void)?
    /// Kept alive so its identity cannot be reused by a later line.
    @MainActor var current: AVSpeechUtterance?

    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
        report(utterance)
    }

    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didCancel utterance: AVSpeechUtterance) {
        report(utterance)
    }

    private nonisolated func report(_ utterance: AVSpeechUtterance) {
        let id = ObjectIdentifier(utterance)
        Task { @MainActor in self.onEnd?(id) }
    }
}
