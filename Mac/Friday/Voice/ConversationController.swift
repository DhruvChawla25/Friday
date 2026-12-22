// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Observation

/// Runs a spoken conversation: `Conversation` decides, this carries it out.
@MainActor
@Observable
final class ConversationController {
    /// The mini orb in the centre of the screen.
    @MainActor protocol Stage: AnyObject {
        func show(_ controller: ConversationController)
        func hide()
    }

    private(set) var conversation = Conversation()

    @ObservationIgnored private let listener: any SpeechListening
    @ObservationIgnored private let speaker: any ConversationSpeaking
    @ObservationIgnored private let stage: any Stage
    @ObservationIgnored private let respond: @MainActor (String) async -> String?
    @ObservationIgnored private let now: @MainActor () -> TimeInterval
    /// The one thing going on: a line being said, a turn being heard, or a command running.
    @ObservationIgnored private var step: Task<Void, Never>?

    init(
        listener: any SpeechListening, speaker: any ConversationSpeaking, stage: any Stage,
        now: @escaping @MainActor () -> TimeInterval = { ProcessInfo.processInfo.systemUptime },
        respond: @escaping @MainActor (String) async -> String?
    ) {
        self.listener = listener
        self.speaker = speaker
        self.stage = stage
        self.now = now
        self.respond = respond
    }

    var isOpen: Bool { conversation.isOpen }

    /// Starts a conversation, or ends the one that is open.
    func toggle() { send(.toggled) }

    private func send(_ event: Conversation.Event) {
        for effect in conversation.handle(event, at: now()) { perform(effect) }
    }

    private func perform(_ effect: Conversation.Effect) {
        switch effect {
        case .show: stage.show(self)
        case .hide:
            // A command already running finishes; its reply waits in the dashboard.
            step?.cancel()
            step = nil
            stage.hide()
        case .stopListening: listener.stop()
        case .stopSpeaking: speaker.stopSpeaking()
        case .say(let text):
            next { controller in
                await controller.speaker.say(text)
                return .finishedSpeaking
            }
        case .run(let words):
            next { controller in
                .replied(await controller.respond(words) ?? String(localized: "Still busy with the last command."))
            }
        case .listen:
            next { await $0.hearOneTurn() }
        }
    }

    /// Runs one step and feeds its outcome back, unless the conversation has moved on.
    private func next(_ work: @escaping @MainActor (ConversationController) async -> Conversation.Event) {
        step?.cancel()
        step = Task { [weak self] in
            guard let self else { return }
            let event = await work(self)
            if !Task.isCancelled { self.send(event) }
        }
    }

    private func hearOneTurn() async -> Conversation.Event {
        do {
            for try await heard in try await listener.listen() {
                if Task.isCancelled { break }
                switch heard {
                case .partial(let words): send(.hearing(words))
                case .finished(let words): return .said(words)
                }
            }
            return .quiet
        } catch let problem as ListeningProblem {
            return .failed(problem.message)
        } catch {
            return .failed(String(localized: "The microphone stopped working."))
        }
    }
}
