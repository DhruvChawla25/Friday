// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// What a listener reports while you talk.
enum Heard: Equatable, Sendable {
    /// Your words so far; they may still change.
    case partial(String)
    /// You stopped talking; this is the whole sentence.
    case finished(String)
}

/// Why Friday cannot listen, in words it can say.
struct ListeningProblem: Error, Equatable {
    let message: String
}

/// Turns speech into text on this Mac.
@MainActor
protocol SpeechListening: AnyObject {
    /// Opens the microphone for one turn. The stream ends after `.finished`,
    /// or without it when nothing was said for a long time. Ending the
    /// iteration, or `stop()`, closes the microphone.
    func listen() async throws -> AsyncThrowingStream<Heard, any Error>
    func stop()
}

/// Says a line and reports when it is over.
@MainActor
protocol ConversationSpeaking: AnyObject {
    func say(_ text: String) async
    func stopSpeaking()
}

/// Stands in until speech recognition (T36) exists.
@MainActor
final class NoListener: SpeechListening {
    func listen() async throws -> AsyncThrowingStream<Heard, any Error> {
        throw ListeningProblem(message: String(localized: "I cannot listen yet."))
    }

    func stop() {}
}
