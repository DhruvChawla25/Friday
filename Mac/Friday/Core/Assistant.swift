// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Observation

/// The app-wide coordinator: holds the conversation log and routes commands.
///
/// The log lives in memory only (never on disk). The newest exchange is shown
/// on top; older ones form the history, which expires after 24 hours.
@MainActor
@Observable
final class Assistant {
    struct Exchange: Identifiable, Equatable {
        let id = UUID()
        let request: String
        let reply: String
        let date: Date
    }

    static let historyLifetime: TimeInterval = 24 * 60 * 60

    /// Oldest first.
    private(set) var exchanges: [Exchange] = []
    private(set) var isWorking = false

    let memory: MemoryStore
    private let registry: SkillRegistry
    private let now: @MainActor () -> Date
    private let speaker: (any ReplySpeaking)?
    private var pruneTimer: Timer?
    /// The question Friday asked last, and when.
    private var pending: (question: FollowUp, date: Date)?

    init(
        memory: MemoryStore, registry: SkillRegistry, speaker: (any ReplySpeaking)? = nil,
        now: @escaping @MainActor () -> Date = { .now }
    ) {
        self.memory = memory
        self.registry = registry
        self.speaker = speaker
        self.now = now
    }

    /// The most recent command and reply.
    var latest: Exchange? { exchanges.last }

    /// Everything before the latest exchange, newest first.
    var history: [Exchange] { exchanges.dropLast().reversed() }

    /// Runs a command and returns the reply (nil if empty or another command
    /// is still running). Replies to voice commands are also spoken aloud.
    @discardableResult
    func submit(_ text: String, source: CommandSource = .typed) async -> String? {
        let request = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !request.isEmpty, !isWorking else { return nil }
        isWorking = true
        defer { isWorking = false }
        let reply: String
        switch answerToQuestion(request) {
        case .say(let line)?: reply = line
        case .run(let command)?: reply = await registry.respond(to: command)
        case nil:
            reply = await registry.respond(to: request)
            pending = FollowUp.question(after: request, reply: reply).map { ($0, now()) }
        }
        exchanges.append(Exchange(request: request, reply: reply, date: now()))
        speaker?.speak(reply, source: source)
        pruneExpired()
        return reply
    }

    /// Reads `request` as the answer to Friday's last question, if it is one.
    private func answerToQuestion(_ request: String) -> FollowUp.Answer? {
        guard let (question, date) = pending else { return nil }
        pending = nil
        guard now().timeIntervalSince(date) < FollowUp.lifetime else { return nil }
        return question.answer(request, earlier: exchanges.dropLast().last?.request) { registry.isCommand($0) }
    }

    /// Logs something Friday says by itself, such as a timer that ended.
    /// Read out like a spoken reply unless `aloud` is false.
    func announce(_ line: String, about subject: String, aloud: Bool = true) {
        exchanges.append(Exchange(request: subject, reply: line, date: now()))
        if aloud { speaker?.speak(line, source: .voice) }
        pruneExpired()
    }

    /// Deletes exchanges older than 24 hours.
    func pruneExpired() {
        let cutoff = now().addingTimeInterval(-Self.historyLifetime)
        exchanges.removeAll { $0.date < cutoff }
    }

    /// Prunes every few minutes so expired entries vanish even while idle.
    func startPruning() {
        pruneTimer?.invalidate()
        pruneTimer = Timer.scheduledTimer(withTimeInterval: 5 * 60, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.pruneExpired() }
        }
        pruneTimer?.tolerance = 60
    }

    func clearLog() {
        exchanges.removeAll()
        pending = nil
    }

    static func makeDefault(
        connections: Connections, media: MediaCenter, speaker: Speaker, timers: TimerStore,
        memory: MemoryStore = .standard
    ) -> Assistant {
        let registry = SkillRegistry(
            skills: standardSkills(
                capturer: ScreenCaptureCoordinator.shared,
                whatsapp: { staysInFront in await connections.checkWhatsApp(staysInFront: staysInFront) },
                media: { action in
                    switch action {
                    case .nowPlaying: await media.describeNowPlaying()
                    case .playPause: await media.send(.playPause)
                    case .next: await media.send(.next)
                    case .previous: await media.send(.previous)
                    }
                },
                launcher: WorkspaceAppLauncher(),
                lister: WorkspaceRunningAppLister(),
                sampler: WorkspaceAppUsageSampler(),
                quitter: WorkspaceAppQuitter(),
                memory: memory,
                timers: timers,
                agenda: EventKitAgenda()),
            brain: .live)
        return Assistant(memory: memory, registry: registry, speaker: speaker)
    }

    /// Every skill, in the order they are tried. The evaluation set
    /// (FridayTests/Evaluation) routes through this same list.
    static func standardSkills(
        capturer: any CapturePerforming,
        whatsapp: @escaping @Sendable (_ staysInFront: Bool) async -> String,
        media: @escaping @Sendable (MediaSkill.Action) async -> String,
        launcher: any AppLaunching,
        lister: any RunningAppListing,
        sampler: any AppUsageSampling,
        quitter: any AppQuitting,
        memory: MemoryStore,
        timers: TimerStore,
        agenda: any AgendaStoring
    ) -> [any Skill] {
        [
            // Before all others: the prompt may hold any of their words. It has to name the AI.
            AgentPromptSkill(),
            // After it, so "ask Claude to update me about …" stays Claude's. Strict, and before Time ("… today").
            ProjectSkill(),
            // Before opening apps, so "open snipping tool" is a snip, not an app launch. Its phrases are strict.
            CaptureSkill(capturer: capturer),
            // Before Time, which takes every sentence with "time" in it.
            TimerSkill(store: timers),
            // Before TimeSkill, which takes any sentence with "today" or "time" in it. Strict too.
            AgendaSkill(store: agenda),
            WhatsAppSkill(check: whatsapp),
            MediaSkill(perform: media),
            TimeSkill(),
            InstallSkill(),
            TrashSkill(),
            OpenAppSkill(launcher: launcher),
            RunningAppsSkill(lister: lister),
            AppUsageSkill(sampler: sampler),
            QuitAppSkill(quitter: quitter),
            MemorySkill(memory: memory),
        ]
    }
}
