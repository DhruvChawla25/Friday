// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import SwiftUI
import UniformTypeIdentifiers

struct SettingsView: View {
    let memory: MemoryStore
    let shortcut: DashboardShortcut
    var onResetOrb: () -> Void = {}
    var onShowWelcome: () -> Void = {}
    @AppStorage(MemoryStore.enabledKey) private var memoryEnabled = false
    @AppStorage(Connections.showNamesKey) private var whatsappShowNames = true
    @AppStorage(TalkKeyWatcher.enabledKey) private var talkKey = true
    @AppStorage(Speaker.enabledKey) private var speakReplies = true
    @AppStorage(Speaker.voiceKey) private var speechVoice = ""
    @AppStorage(Speaker.rateKey) private var speechRate = Speaker.defaultRate
    @State private var launchAtLogin = LaunchAtLogin().isEnabled
    @State private var exporting = false
    @State private var status: String?
    @State private var confirmingWipe = false

    var body: some View {
        Form {
            Section {
                Toggle("Open Friday when I log in", isOn: $launchAtLogin)
                    .onChange(of: launchAtLogin) { _, wanted in
                        launchAtLogin = LaunchAtLogin().set(wanted)
                    }
                Button("Show the welcome again", action: onShowWelcome)
                    .accessibilityHint("Explains Friday, its privacy promise and its permissions")
            } header: {
                Text("General")
            }

            Section {
                ShortcutRecorder(shortcut: shortcut)
            } header: {
                Text("Shortcut")
            }

            Section {
                Toggle("Remember facts I tell Friday", isOn: $memoryEnabled)
                Text("Stored as plain text in memory.txt on this Mac only. Off by default.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            } header: {
                Text("Memory")
            }

            Section {
                HStack {
                    Button("Show in Finder") {
                        try? memory.ensureFile()
                        NSWorkspace.shared.activateFileViewerSelecting([memory.fileURL])
                    }
                    .accessibilityHint("Shows memory.txt in a Finder window")
                    Button("Export…") { exporting = true }
                        .accessibilityHint("Saves a copy of your remembered facts as a text file")
                    Spacer()
                    Button("Wipe", role: .destructive) { confirmingWipe = true }
                        .accessibilityHint("Deletes every fact Friday remembers. Asks first.")
                        .confirmationDialog(
                            "Wipe all remembered facts?",
                            isPresented: $confirmingWipe
                        ) {
                            Button("Wipe", role: .destructive) {
                                status = (try? memory.wipe()) != nil ? "Memory wiped." : "Wipe failed."
                            }
                            Button("Cancel", role: .cancel) {}
                        } message: {
                            Text("This deletes memory.txt's facts. It can't be undone.")
                        }
                }
                if let status {
                    Text(status).font(.caption).foregroundStyle(.secondary)
                }
            }

            Section {
                Toggle("Double-tap Right Option to talk", isOn: $talkKey)
                Text(
                    "Friday answers aloud and listens again, hands-free. Press Right Option once, or say \"goodbye\", to end. No Accessibility permission needed: Friday only checks whether that one key is down."
                )
                .font(.caption)
                .foregroundStyle(.secondary)
                SpeechLanguagePicker()
                Toggle("Speak replies to voice commands", isOn: $speakReplies)
                Picker("Voice", selection: $speechVoice) {
                    Text("System voice").tag("")
                    ForEach(Speaker.availableVoices(), id: \.id) { voice in
                        Text(voice.name).tag(voice.id)
                    }
                }
                .disabled(!speakReplies)
                Slider(value: $speechRate, in: Speaker.rateRange) {
                    Text("Speed")
                }
                .disabled(!speakReplies)
                Text(
                    "Heard and spoken on this Mac only; nothing you say is saved as audio. Typed commands are never read aloud."
                )
                .font(.caption)
                .foregroundStyle(.secondary)
            } header: {
                Text("Voice")
            }

            Section {
                Toggle("Show who sent unread messages", isOn: $whatsappShowNames)
                Text(
                    "Friday reads unread numbers (and chat names, if on) from WhatsApp's own data on this Mac, read-only. Never messages, never online."
                )
                .font(.caption)
                .foregroundStyle(.secondary)
            } header: {
                Text("WhatsApp")
            }

            Section {
                LabeledContent("Position", value: "Drag the orb; Friday remembers it per app")
                Button("Reset orb positions", action: onResetOrb)
            } header: {
                Text("Orb")
            }

            Section {
                LabeledContent("Network access", value: "None (blocked by macOS sandbox)")
                LabeledContent("Account", value: "Not required")
                LabeledContent("WhatsApp", value: "Chat names and unread numbers only")
            } header: {
                Text("Privacy")
            }
        }
        .formStyle(.grouped)
        .frame(width: 460)
        .onChange(of: status) { _, newValue in
            guard let newValue else { return }
            AccessibilityNotification.Announcement(newValue).post()
        }
        .fileExporter(
            isPresented: $exporting,
            document: MemoryDocument(text: memoryText()),
            contentType: .plainText,
            defaultFilename: "friday-memory.txt"
        ) { result in
            if case .success = result { status = "Exported." }
        }
    }

    private func memoryText() -> String {
        (try? String(contentsOf: memory.fileURL, encoding: .utf8)) ?? MemoryStore.header
    }
}

private struct MemoryDocument: FileDocument {
    static let readableContentTypes: [UTType] = [.plainText]
    var text: String

    init(text: String) { self.text = text }

    init(configuration: ReadConfiguration) throws {
        text = String(decoding: configuration.file.regularFileContents ?? Data(), as: UTF8.self)
    }

    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper {
        FileWrapper(regularFileWithContents: Data(text.utf8))
    }
}
