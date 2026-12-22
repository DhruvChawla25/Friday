// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Testing

@testable import Friday

@MainActor
struct FirstRunTests {
    private let now = Date(timeIntervalSince1970: 1_000_000)
    private let missing = URL(filePath: "/nonexistent/memory.txt")

    private func withDefaults(_ body: (UserDefaults) throws -> Void) rethrows {
        let suite = "FirstRunTests-\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: suite)!
        defer { defaults.removePersistentDomain(forName: suite) }
        try body(defaults)
    }

    private func firstRun(_ defaults: UserDefaults, memory: URL? = nil, age: TimeInterval? = 3) -> FirstRun {
        FirstRun(
            defaults: defaults, memoryFile: memory ?? missing,
            containerCreated: age.map { now.addingTimeInterval(-$0) }, now: now)
    }

    @Test func freshInstallShowsItOnce() {
        withDefaults { defaults in
            #expect(firstRun(defaults).shouldShowWelcome)
            firstRun(defaults).markShown()
            #expect(!firstRun(defaults).shouldShowWelcome)
        }
    }

    @Test func anOldContainerMeansFridayWasUsedBefore() {
        withDefaults { defaults in
            #expect(!firstRun(defaults, age: 86_400).shouldShowWelcome)
            #expect(firstRun(defaults, age: FirstRun.freshWindow).shouldShowWelcome)
            // A clock set back must not hide it.
            #expect(firstRun(defaults, age: -60).shouldShowWelcome)
        }
    }

    @Test func unknownContainerAgeFallsBackToOtherTraces() {
        withDefaults { defaults in
            #expect(firstRun(defaults, age: nil).shouldShowWelcome)
            // Even a setting that was turned off is a sign of use.
            defaults.set(false, forKey: TalkKeyWatcher.enabledKey)
            #expect(!firstRun(defaults, age: nil).shouldShowWelcome)
        }
    }

    @Test func movedOrbMeansFridayWasUsedBefore() {
        withDefaults { defaults in
            defaults.set(["desktop": [1.0, 2.0]], forKey: OrbPositionStore.defaultsKey)
            #expect(!firstRun(defaults).shouldShowWelcome)
        }
    }

    @Test func aMemoryFileMeansFridayWasUsedBefore() throws {
        let file = FileManager.default.temporaryDirectory.appending(path: "\(UUID().uuidString).txt")
        try Data().write(to: file)
        defer { try? FileManager.default.removeItem(at: file) }
        withDefaults { #expect(!firstRun($0, memory: file).shouldShowWelcome) }
    }

    /// The real app is sandboxed, so macOS must be able to tell when its container was made.
    @Test func containerAgeIsReadableInTheSandbox() throws {
        let created = try #require(FirstRun.containerCreationDate())
        #expect(created <= Date.now)
        #expect(created > Date(timeIntervalSince1970: 1_700_000_000))
    }
}

@MainActor
struct WelcomeModelTests {
    /// Answers without macOS. Records every request, so a test can show there was none.
    private final class FakeSystem: PermissionAsking {
        var states: [Permission: PermissionState] = [:]
        var answers: [Permission: PermissionState] = [:]
        var requested: [Permission] = []
        var opened: [Permission] = []
        var duringRequest: (() async -> Void)?

        func state(of permission: Permission) async -> PermissionState? { states[permission] }
        func request(_ permission: Permission) async -> PermissionState {
            requested.append(permission)
            await duringRequest?()
            let answer = answers[permission] ?? .refused
            states[permission] = answer
            return answer
        }
        func openSettings(for permission: Permission) { opened.append(permission) }
    }

    private func make(_ states: [Permission: PermissionState]) async -> (WelcomeModel, FakeSystem) {
        let system = FakeSystem()
        system.states = states
        let model = WelcomeModel(system: system, onFinish: {})
        await model.refresh()
        return (model, system)
    }

    private func row(_ permission: Permission, in model: WelcomeModel) throws -> WelcomeModel.Row {
        try #require(model.rows.first { $0.permission == permission })
    }

    @Test func threePagesThenDone() {
        var finished = 0
        let model = WelcomeModel(system: FakeSystem(), onFinish: { finished += 1 })
        #expect(model.page == .about)
        model.goBack()
        #expect(model.page == .about)
        model.advance()
        #expect(model.page == .privacy)
        model.advance()
        #expect(model.page == .connect)
        #expect(finished == 0)
        model.advance()
        #expect(model.page == .connect)
        #expect(finished == 1)
        model.goBack()
        #expect(model.page == .privacy)
    }

    @Test func listsOnlyWhatThisMacHasAndNeverPromptsByItself() async {
        let (model, system) = await make([
            .calendar: .undecided, .microphone: .allowed, .automation(.spotify): .appClosed,
        ])
        #expect(model.rows.map(\.permission) == [.calendar, .microphone, .automation(.spotify)])
        #expect(model.rows.map(\.action) == [.ask, nil, nil])
        #expect(system.requested.isEmpty)
    }

    @Test func allowingAsksOnce() async throws {
        let (model, system) = await make([.calendar: .undecided])
        system.answers[.calendar] = .allowed
        await model.act(on: .calendar)
        await model.act(on: .calendar)
        #expect(system.requested == [.calendar])
        #expect(try row(.calendar, in: model).state == .allowed)
        #expect(try row(.calendar, in: model).action == nil)
    }

    @Test func oneQuestionAtATimeAndARefreshDoesNotDisturbIt() async throws {
        let (model, system) = await make([.calendar: .undecided, .microphone: .undecided])
        system.answers[.calendar] = .allowed
        system.duringRequest = {
            // The prompt takes focus, which refreshes; and the user clicks another button.
            await model.refresh()
            #expect(model.rows.first?.state == .asking)
            await model.act(on: .microphone)
        }
        await model.act(on: .calendar)
        #expect(system.requested == [.calendar])
        #expect(try row(.calendar, in: model).state == .allowed)
    }

    @Test func notNowIsFinal() async throws {
        let (model, system) = await make([.microphone: .undecided])
        model.skip(.microphone)
        await model.refresh()
        await model.act(on: .microphone)
        let skipped = try row(.microphone, in: model)
        #expect(skipped.isSkipped)
        #expect(skipped.action == nil)
        #expect(skipped.note == Permission.microphone.later)
        #expect(system.requested.isEmpty)
    }

    @Test func refusalOffersSettingsButOpensNothing() async throws {
        let (model, system) = await make([.calendar: .undecided])
        await model.act(on: .calendar)
        #expect(try row(.calendar, in: model).action == .openSettings)
        #expect(system.opened.isEmpty)
        await model.act(on: .calendar)
        #expect(system.opened == [.calendar])
        #expect(system.requested == [.calendar])
    }

    @Test func grantingInSystemSettingsShowsOnReturn() async throws {
        let (model, system) = await make([.calendar: .refused, .microphone: .undecided])
        model.skip(.microphone)
        system.states = [.calendar: .allowed, .microphone: .allowed]
        await model.refresh()
        #expect(try row(.calendar, in: model).state == .allowed)
        #expect(try row(.microphone, in: model).note == String(localized: "Allowed"))
    }

    @Test func screenRecordingRemembersTheRefusalMacOSCannotReport() async throws {
        let (model, system) = await make([.screenRecording: .undecided])
        await model.act(on: .screenRecording)
        system.states[.screenRecording] = .undecided
        await model.refresh()
        #expect(try row(.screenRecording, in: model).action == .openSettings)
        system.states[.screenRecording] = .allowed
        await model.refresh()
        #expect(try row(.screenRecording, in: model).state == .allowed)
    }

    @Test func everyPermissionIsExplainedInOneSentence() {
        #expect(Permission.all.count == 6)
        for permission in Permission.all {
            #expect(permission.reason.hasSuffix("."))
            #expect(permission.reason.filter { $0 == "." }.count == 1)
            #expect(!permission.later.isEmpty)
        }
    }

    @Test func macOSAnswersMapToStates() {
        #expect(SystemPermissions.state(CalendarSource.Access.needsPrompt) == .undecided)
        #expect(SystemPermissions.state(CalendarSource.Access.denied) == .refused)
        #expect(SystemPermissions.state(.undetermined) == .undecided)
        #expect(SystemPermissions.state(AppleEventAccess.notRunning) == .appClosed)
        #expect(SystemPermissions.state(AppleEventAccess.denied) == .refused)
        #expect(SystemPermissions.state(AppleEventAccess.granted) == .allowed)
    }
}
