// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Testing

@testable import Friday

/// One real phrase and the skill that should answer it (nil: Friday should
/// say it does not understand). `expectedArgs.app` is the app name the
/// skill should act on.
struct EvaluationPhrase: Decodable, Sendable {
    let text: String
    let expectedTool: String?
    let expectedArgs: [String: String]?
}

private final class EvaluationBundle {}

private struct NoCapture: CapturePerforming {
    func capture(_ kind: CaptureKind) async -> CaptureOutcome { .cancelled }
}

private struct NoLaunch: AppLaunching {
    func launchApp(named name: String) async -> LaunchResult { .notFound }
}

private struct NoQuit: AppQuitting {
    func runningApps() -> [RunningAppInfo] { [] }
    func terminate(_ app: RunningAppInfo) -> Bool { false }
}

/// Routes every phrase in phrases.json through Friday's real skill list and
/// prints the accuracy. Friday's router is rule-based today, so this runs
/// everywhere, CI included; once free-form commands go through the
/// on-device model (#15), its score is tracked here too. Target: ≥ 90%
/// before v0.4.0.
@MainActor
struct RoutingEvaluationTests {
    /// The score may rise; it must never fall below this (82% on 2026-12-23). Raise it when routing improves.
    static let floor = 0.82

    static func loadPhrases() throws -> [EvaluationPhrase] {
        let url = try #require(Bundle(for: EvaluationBundle.self).url(forResource: "phrases", withExtension: "json"))
        return try JSONDecoder().decode([EvaluationPhrase].self, from: Data(contentsOf: url))
    }

    static func makeRegistry() -> SkillRegistry {
        let dir = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        let memory = MemoryStore(
            fileURL: dir.appending(path: "memory.txt"), defaultsSuite: "friday.eval.\(UUID().uuidString)")
        return SkillRegistry(
            skills: Assistant.standardSkills(
                capturer: NoCapture(), whatsapp: { _ in "" }, media: { _ in "" }, launcher: NoLaunch(),
                lister: FakeLister(apps: []), sampler: FakeUsageSampler(), quitter: NoQuit(), memory: memory,
                timers: TimerStore(defaults: ForgetfulDefaults()),
                agenda: FakeAgenda()))
    }

    /// The app name a routed command would act on, for skills that take one.
    static func appArgument(_ command: Command, tool: String?) -> String? {
        switch tool {
        case "Open app": command.argument(after: "open") ?? command.argument(after: "launch")
        case "Quit app": command.argument(after: "close") ?? command.argument(after: "quit")
        default: nil
        }
    }

    @Test func phraseSetIsWellFormed() throws {
        let phrases = try Self.loadPhrases()
        #expect(phrases.count == 50)
        #expect(Set(phrases.map { $0.text.lowercased() }).count == phrases.count, "duplicate phrase")
        let names = Set(Self.makeRegistry().skills.map(\.name))
        for phrase in phrases {
            if let tool = phrase.expectedTool { #expect(names.contains(tool), "unknown tool \(tool)") }
        }
    }

    @Test func accuracy() throws {
        let phrases = try Self.loadPhrases()
        let registry = Self.makeRegistry()
        var misses: [String] = []
        for phrase in phrases {
            let command = Command(phrase.text).core
            let tool = registry.skill(for: command)?.name
            var correct = tool == phrase.expectedTool
            if correct, let app = phrase.expectedArgs?["app"] {
                correct = Self.appArgument(command, tool: tool) == app
            }
            if !correct {
                misses.append("  \"\(phrase.text)\": expected \(phrase.expectedTool ?? "none"), got \(tool ?? "none")")
            }
        }
        let score = Double(phrases.count - misses.count) / Double(phrases.count)
        let percent = Int((score * 100).rounded())
        print("Routing accuracy: \(percent)% (\(phrases.count - misses.count)/\(phrases.count))")
        if !misses.isEmpty { print("Misses:\n" + misses.joined(separator: "\n")) }
        #expect(score >= Self.floor, "Routing accuracy fell to \(percent)%")
    }
}
