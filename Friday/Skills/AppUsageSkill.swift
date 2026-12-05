// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import AppKit
import Darwin

/// How heavy one open app is right now. Helper processes (e.g. Chrome's
/// renderers) are counted under the app that owns them.
struct AppUsage: Sendable, Equatable {
    let name: String
    let memoryBytes: UInt64
    /// Share of one CPU core over the sampling window (100 = one full core).
    let cpuPercent: Double
}

protocol AppUsageSampling: Sendable {
    func usage() async -> [AppUsage]?
}

/// Answers "what's using my Mac" with the heaviest apps by memory and CPU.
struct AppUsageSkill: Skill {
    let name = "App usage"
    let example = "what's using my mac"

    let sampler: any AppUsageSampling
    var limit = 5

    private static let phrases: Set<String> = [
        "what's using my mac", "whats using my mac", "what is using my mac", "what's slowing my mac",
        "what is slowing my mac", "what's slowing down my mac", "heavy apps", "which apps are heavy",
        "what's using memory", "what is using memory", "what's using cpu", "what is using cpu",
        "top apps",
    ]

    func canHandle(_ command: Command) -> Bool {
        Self.phrases.contains(command.normalized.replacingOccurrences(of: "\u{2019}", with: "'"))
    }

    func handle(_ command: Command) async -> String {
        guard let usage = await sampler.usage() else { return "Could not read app usage right now." }
        return Self.describe(usage, limit: limit)
    }

    static func describe(_ usage: [AppUsage], limit: Int = 5) -> String {
        guard !usage.isEmpty else { return "No apps are open." }
        let byMemory = usage.sorted { $0.memoryBytes > $1.memoryBytes }.prefix(limit)
            .map { "\($0.name) \(formatMemory($0.memoryBytes))" }
        let busy = usage.filter { $0.cpuPercent >= 1 }.sorted { $0.cpuPercent > $1.cpuPercent }.prefix(limit)
        let cpu =
            busy.isEmpty
            ? "nothing busy"
            : busy.map { "\($0.name) \(Int($0.cpuPercent.rounded()))%" }.joined(separator: ", ")
        return "Memory: \(byMemory.joined(separator: ", ")). CPU: \(cpu). Say \"close <app>\" to quit one."
    }

    static func formatMemory(_ bytes: UInt64) -> String {
        let megabytes = Double(bytes) / 1_048_576
        if megabytes >= 1024 { return String(format: "%.1f GB", megabytes / 1024) }
        return "\(Int(megabytes.rounded())) MB"
    }

    /// Adds up per-process samples into one entry per app. A process belongs
    /// to the app whose bundle contains its executable.
    static func combine(
        apps: [(name: String, bundlePath: String)],
        before: [Int32: ProcessUsage.Sample],
        after: [Int32: ProcessUsage.Sample],
        elapsedNanoseconds: UInt64
    ) -> [AppUsage] {
        guard elapsedNanoseconds > 0 else { return [] }
        // Longest bundle path first, so an app nested in another's bundle wins.
        let ordered = apps.map {
            (name: $0.name, prefix: $0.bundlePath.hasSuffix("/") ? $0.bundlePath : $0.bundlePath + "/")
        }
        .sorted { $0.prefix.count > $1.prefix.count }
        var memory: [String: UInt64] = [:]
        var cpu: [String: UInt64] = [:]
        for (pid, sample) in after {
            guard let app = ordered.first(where: { sample.path.hasPrefix($0.prefix) }) else { continue }
            memory[app.name, default: 0] += sample.residentBytes
            if let old = before[pid], sample.cpuNanoseconds >= old.cpuNanoseconds {
                cpu[app.name, default: 0] += sample.cpuNanoseconds - old.cpuNanoseconds
            }
        }
        return memory.map { name, bytes in
            AppUsage(
                name: name, memoryBytes: bytes,
                cpuPercent: Double(cpu[name] ?? 0) / Double(elapsedNanoseconds) * 100)
        }
    }
}

/// Reads per-process memory and CPU time with `proc_pidinfo`, the call
/// Activity Monitor uses. Never reads arguments, memory contents or environment.
enum ProcessUsage {
    struct Sample: Sendable, Equatable {
        let path: String
        let residentBytes: UInt64
        let cpuNanoseconds: UInt64
    }

    /// Every process whose path and usage macOS lets Friday read.
    static func current() -> [Int32: Sample] {
        guard let processes = ProcessList.current() else { return [:] }
        var timebase = mach_timebase_info_data_t()
        mach_timebase_info(&timebase)
        var samples: [Int32: Sample] = [:]
        for pid in processes.names.keys {
            var info = proc_taskinfo()
            let size = Int32(MemoryLayout<proc_taskinfo>.size)
            guard proc_pidinfo(pid, PROC_PIDTASKINFO, 0, &info, size) == size else { continue }
            var buffer = [CChar](repeating: 0, count: Int(MAXPATHLEN) * 4)
            guard proc_pidpath(pid, &buffer, UInt32(buffer.count)) > 0 else { continue }
            // CPU times are in Mach ticks on Apple silicon.
            let ticks = info.pti_total_user + info.pti_total_system
            let nanoseconds = ticks * UInt64(timebase.numer) / UInt64(max(timebase.denom, 1))
            let path = String(decoding: buffer.prefix { $0 != 0 }.map { UInt8(bitPattern: $0) }, as: UTF8.self)
            samples[pid] = Sample(path: path, residentBytes: info.pti_resident_size, cpuNanoseconds: nanoseconds)
        }
        return samples
    }
}

/// Samples the open (Dock) apps twice, one second apart.
struct WorkspaceAppUsageSampler: AppUsageSampling {
    var window: Duration = .seconds(1)

    func usage() async -> [AppUsage]? {
        let apps = await MainActor.run {
            NSWorkspace.shared.runningApplications
                .filter { $0.activationPolicy == .regular }
                .compactMap { app -> (name: String, bundlePath: String)? in
                    guard let name = app.localizedName, let url = app.bundleURL else { return nil }
                    return (name, url.path)
                }
        }
        let start = DispatchTime.now().uptimeNanoseconds
        let before = await Task.detached(priority: .utility) { ProcessUsage.current() }.value
        try? await Task.sleep(for: window)
        let after = await Task.detached(priority: .utility) { ProcessUsage.current() }.value
        guard !after.isEmpty else { return nil }
        let elapsed = DispatchTime.now().uptimeNanoseconds - start
        return AppUsageSkill.combine(apps: apps, before: before, after: after, elapsedNanoseconds: elapsed)
    }
}
