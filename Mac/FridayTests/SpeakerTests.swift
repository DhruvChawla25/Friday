// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Testing

@testable import Friday

@MainActor
private final class RecordingSpeaker: ReplySpeaking {
    var spoken: [(String, CommandSource)] = []
    func speak(_ reply: String, source: CommandSource) { spoken.append((reply, source)) }
}

private struct FixedSkill: Skill {
    let name = "Fixed"
    let example = "hello"
    func canHandle(_ command: Command) -> Bool { true }
    func handle(_ command: Command) async -> String { "Hi." }
}

@MainActor
struct SpeakerTests {
    @Test func speaksOnlyVoiceRepliesWhenEnabled() {
        #expect(Speaker.shouldSpeak("Hi.", source: .voice, enabled: true))
        #expect(!Speaker.shouldSpeak("Hi.", source: .typed, enabled: true))
        #expect(!Speaker.shouldSpeak("Hi.", source: .voice, enabled: false))
        #expect(!Speaker.shouldSpeak("  ", source: .voice, enabled: true))
    }

    @Test func rateIsClampedToACalmRange() {
        #expect(Speaker.clampedRate(nil) == Speaker.defaultRate)
        #expect(Speaker.clampedRate(.nan) == Speaker.defaultRate)
        #expect(Speaker.clampedRate(0.1) == Speaker.rateRange.lowerBound)
        #expect(Speaker.clampedRate(2) == Speaker.rateRange.upperBound)
        #expect(Speaker.clampedRate(0.5) == 0.5)
    }

    @Test func settingsReadFromDefaults() throws {
        let suite = "friday.tests.\(UUID().uuidString)"
        let defaults = try #require(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        let speaker = Speaker(defaults: defaults)
        #expect(speaker.isEnabled)
        #expect(speaker.voiceIdentifier == nil)
        #expect(speaker.rate == Speaker.defaultRate)

        defaults.set(false, forKey: Speaker.enabledKey)
        defaults.set("com.apple.voice.compact.en-GB.Daniel", forKey: Speaker.voiceKey)
        defaults.set(0.35, forKey: Speaker.rateKey)
        #expect(!speaker.isEnabled)
        #expect(speaker.voiceIdentifier == "com.apple.voice.compact.en-GB.Daniel")
        #expect(speaker.rate == 0.35)
    }

    @Test func assistantPassesTheCommandSourceToTheSpeaker() async {
        let dir = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        let memory = MemoryStore(
            fileURL: dir.appending(path: "memory.txt"), defaultsSuite: "friday.tests.\(UUID().uuidString)")
        let speaker = RecordingSpeaker()
        let assistant = Assistant(
            memory: memory, registry: SkillRegistry(skills: [FixedSkill()]), speaker: speaker)

        await assistant.submit("hello")
        await assistant.submit("hello", source: .voice)

        #expect(speaker.spoken.map(\.0) == ["Hi.", "Hi."])
        #expect(speaker.spoken.map(\.1) == [.typed, .voice])
    }

    @Test func announcementsAreLoggedAndSpokenUnlessSilent() {
        let dir = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        let memory = MemoryStore(
            fileURL: dir.appending(path: "memory.txt"), defaultsSuite: "friday.tests.\(UUID().uuidString)")
        let speaker = RecordingSpeaker()
        let assistant = Assistant(memory: memory, registry: SkillRegistry(skills: []), speaker: speaker)

        assistant.announce("The tea timer is done.", about: "Timer")
        assistant.announce("The egg timer is done.", about: "Timer", aloud: false)

        #expect(assistant.exchanges.map(\.reply) == ["The tea timer is done.", "The egg timer is done."])
        #expect(assistant.latest?.request == "Timer")
        #expect(speaker.spoken.map(\.0) == ["The tea timer is done."])
        #expect(speaker.spoken.map(\.1) == [.voice])
    }
}
