// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import SwiftUI

/// Settings: which language you speak, and whether its model is on this Mac.
struct SpeechLanguagePicker: View {
    @AppStorage(SpokenLanguage.key) private var language = SpokenLanguage.english
    @State private var readiness: SpeechReadiness?
    @State private var isInstalling = false
    @State private var problem: String?
    var engine: any SpeechTranscribing = AppleTranscriber()

    var body: some View {
        Picker("I speak", selection: $language) {
            ForEach(SpokenLanguage.allCases) { Text($0.name).tag($0) }
        }
        .disabled(isInstalling)
        .task(id: language) {
            problem = nil
            readiness = nil
            readiness = await engine.readiness(for: language)
        }
        switch readiness {
        case .needsDownload:
            HStack {
                Text("macOS needs to download the \(language.name) speech model once.")
                    .font(.caption).foregroundStyle(.secondary)
                Spacer()
                if isInstalling { ProgressView().controlSize(.small) }
                Button("Download", action: install).disabled(isInstalling)
            }
        case .unsupported:
            Text("This version of macOS cannot understand \(language.name) offline.")
                .font(.caption).foregroundStyle(.secondary)
        case .ready, nil: EmptyView()
        }
        if let problem { Text(problem).font(.caption).foregroundStyle(.red) }
    }

    private func install() {
        isInstalling = true
        problem = nil
        let wanted = language
        Task {
            do {
                try await engine.install(wanted)
            } catch {
                problem = String(localized: "The download did not finish: \(error.localizedDescription)")
            }
            readiness = await engine.readiness(for: language)
            isInstalling = false
        }
    }
}
