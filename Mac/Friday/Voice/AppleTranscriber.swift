// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

@preconcurrency import AVFoundation
import Speech

/// Apple's on-device speech engine (`SpeechAnalyzer` with `SpeechTranscriber`).
///
/// It has no server mode at all, unlike the older `SFSpeechRecognizer`, so
/// audio cannot leave the Mac. macOS itself stores and downloads the models.
///
/// It cannot be told which names to expect: `AnalysisContext.contextualStrings`
/// is for `DictationTranscriber`, and here it is accepted but changes nothing
/// (tried on macOS 27.3). `SpokenNames` puts the names right afterwards.
struct AppleTranscriber: SpeechTranscribing {
    func readiness(for language: SpokenLanguage) async -> SpeechReadiness {
        guard SpeechTranscriber.isAvailable, let locale = await Self.supported(language) else { return .unsupported }
        let id = locale.identifier(.bcp47)
        let installed = await SpeechTranscriber.installedLocales
        return installed.contains { $0.identifier(.bcp47) == id } ? .ready : .needsDownload
    }

    func install(_ language: SpokenLanguage) async throws {
        guard let locale = await Self.supported(language) else { throw Self.unsupported(language) }
        let request = try await AssetInventory.assetInstallationRequest(supporting: [Self.module(locale)])
        try await request?.downloadAndInstall()
    }

    func start(_ language: SpokenLanguage) async throws -> TranscriptionSession {
        guard let locale = await Self.supported(language) else { throw Self.unsupported(language) }
        // Asks macOS to keep this model. Not being able to is no reason to stop.
        _ = try? await AssetInventory.reserve(locale: locale)
        let transcriber = Self.module(locale)
        guard let format = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: [transcriber]) else {
            throw Self.unsupported(language)
        }
        let analyzer = SpeechAnalyzer(
            modules: [transcriber], options: .init(priority: .userInitiated, modelRetention: .lingering))
        let (audio, input) = AsyncStream.makeStream(of: AnalyzerInput.self)
        try await analyzer.start(inputSequence: audio)

        let transcripts = AsyncThrowingStream<Transcript, any Error> { continuation in
            let reading = Task {
                do {
                    for try await result in transcriber.results {
                        continuation.yield(.init(text: String(result.text.characters), isFinal: result.isFinal))
                    }
                    continuation.finish()
                } catch {
                    continuation.finish(throwing: error)
                }
            }
            continuation.onTermination = { _ in reading.cancel() }
        }
        return TranscriptionSession(
            format: format,
            feed: { input.yield(AnalyzerInput(buffer: $0)) },
            transcripts: transcripts,
            finish: {
                input.finish()
                Task { try? await analyzer.finalizeAndFinishThroughEndOfInput() }
            },
            cancel: {
                input.finish()
                Task { await analyzer.cancelAndFinishNow() }
            })
    }

    private static func module(_ locale: Locale) -> SpeechTranscriber {
        SpeechTranscriber(
            locale: locale, transcriptionOptions: [], reportingOptions: [.volatileResults, .fastResults],
            attributeOptions: [])
    }

    private static func supported(_ language: SpokenLanguage) async -> Locale? {
        await SpeechTranscriber.supportedLocale(equivalentTo: language.locale())
    }

    private static func unsupported(_ language: SpokenLanguage) -> ListeningProblem {
        ListeningProblem(message: String(localized: "This Mac cannot understand \(language.name) offline."))
    }
}
