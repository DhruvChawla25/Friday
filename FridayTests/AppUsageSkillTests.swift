// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Darwin
import Testing

@testable import Friday

struct FakeUsageSampler: AppUsageSampling {
    var result: [AppUsage]?
    func usage() async -> [AppUsage]? { result }
}

struct AppUsageSkillTests {
    @Test(arguments: ["what's using my Mac?", "What is using my mac", "whats using my mac", "top apps"])
    func handlesQuestions(_ text: String) {
        #expect(AppUsageSkill(sampler: FakeUsageSampler()).canHandle(Command(text)))
    }

    @Test(arguments: ["what's running", "open chrome", "close chrome"])
    func leavesOtherCommandsAlone(_ text: String) {
        #expect(!AppUsageSkill(sampler: FakeUsageSampler()).canHandle(Command(text)))
    }

    @Test func listsHeaviestFirstAndOffersClose() async {
        let skill = AppUsageSkill(
            sampler: FakeUsageSampler(result: [
                AppUsage(name: "Notes", memoryBytes: 200 * 1_048_576, cpuPercent: 0.2),
                AppUsage(name: "Chrome", memoryBytes: 3 * 1_073_741_824, cpuPercent: 42.4),
                AppUsage(name: "Xcode", memoryBytes: 900 * 1_048_576, cpuPercent: 7.6),
            ]), limit: 2)
        #expect(
            await skill.handle(Command("what's using my mac"))
                == "Memory: Chrome 3.0 GB, Xcode 900 MB. CPU: Chrome 42%, Xcode 8%. Say \"close <app>\" to quit one.")
    }

    @Test func quietMacSaysNothingBusy() {
        let reply = AppUsageSkill.describe([AppUsage(name: "Notes", memoryBytes: 1_048_576, cpuPercent: 0.1)])
        #expect(reply.contains("CPU: nothing busy."))
    }

    @Test func failureIsReported() async {
        let skill = AppUsageSkill(sampler: FakeUsageSampler(result: nil))
        #expect(await skill.handle(Command("top apps")) == "Could not read app usage right now.")
    }

    @Test func helpersCountTowardsTheirApp() {
        let chrome = "/Applications/Google Chrome.app"
        let before: [Int32: ProcessUsage.Sample] = [
            1: .init(path: chrome + "/Contents/MacOS/Google Chrome", residentBytes: 100, cpuNanoseconds: 1_000),
            2: .init(
                path: chrome + "/Contents/Frameworks/Helper.app/Contents/MacOS/Helper", residentBytes: 50,
                cpuNanoseconds: 0),
        ]
        let after: [Int32: ProcessUsage.Sample] = [
            1: .init(path: chrome + "/Contents/MacOS/Google Chrome", residentBytes: 100, cpuNanoseconds: 251_000),
            2: .init(
                path: chrome + "/Contents/Frameworks/Helper.app/Contents/MacOS/Helper", residentBytes: 50,
                cpuNanoseconds: 250_000),
            // A process started mid-sample: memory counts, CPU does not.
            3: .init(path: chrome + "/Contents/MacOS/Google Chrome", residentBytes: 10, cpuNanoseconds: 999_999),
            // Not inside any open app.
            4: .init(path: "/usr/libexec/daemon", residentBytes: 1_000, cpuNanoseconds: 0),
            // A prefix of another app's name must not match.
            5: .init(path: "/Applications/Google Chrome.app.bak/x", residentBytes: 7, cpuNanoseconds: 0),
        ]
        let usage = AppUsageSkill.combine(
            apps: [("Chrome", chrome)], before: before, after: after, elapsedNanoseconds: 1_000_000)
        #expect(usage == [AppUsage(name: "Chrome", memoryBytes: 160, cpuPercent: 50)])
    }

    @Test func formatsMemory() {
        #expect(AppUsageSkill.formatMemory(512 * 1_048_576) == "512 MB")
        #expect(AppUsageSkill.formatMemory(1_610_612_736) == "1.5 GB")
    }

    @Test func readsThisProcessInsideTheSandbox() {
        // Friday itself is always readable, even sandboxed.
        let samples = ProcessUsage.current()
        let own = samples[getpid()]
        #expect(own != nil)
        #expect((own?.residentBytes ?? 0) > 0)
    }
}
