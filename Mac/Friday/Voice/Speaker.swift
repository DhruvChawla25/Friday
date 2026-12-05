// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import AVFoundation

/// Where a command came from. Only voice commands get a spoken reply.
enum CommandSource: Sendable, Equatable {
    case typed
    case voice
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
final class Speaker: ReplySpeaking {
    static let enabledKey = "speakReplies"
    static let voiceKey = "speechVoice"
    static let rateKey = "speechRate"

    /// A touch slower than the system default, for a calm delivery.
    nonisolated static let defaultRate = 0.45
    nonisolated static let rateRange = 0.3...0.6

    private let defaults: UserDefaults
    private let synthesizer = AVSpeechSynthesizer()

    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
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
        synthesizer.stopSpeaking(at: .immediate)
        let utterance = AVSpeechUtterance(string: reply)
        utterance.rate = Float(rate)
        // Flat delivery: neutral pitch, no emphasis.
        utterance.pitchMultiplier = 1
        utterance.voice =
            voiceIdentifier.flatMap(AVSpeechSynthesisVoice.init(identifier:))
            ?? AVSpeechSynthesisVoice(language: AVSpeechSynthesisVoice.currentLanguageCode())
        synthesizer.speak(utterance)
    }

    /// Installed voices for the Settings picker, sorted by name.
    static func availableVoices() -> [(id: String, name: String)] {
        AVSpeechSynthesisVoice.speechVoices()
            .filter { $0.voiceTraits.isDisjoint(with: .isNoveltyVoice) }
            .map { (id: $0.identifier, name: "\($0.name) (\($0.language))") }
            .sorted { $0.name < $1.name }
    }
}
