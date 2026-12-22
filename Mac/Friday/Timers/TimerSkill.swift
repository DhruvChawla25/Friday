// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// "set a timer for 10 minutes", "how long is left", "cancel the pasta timer".
struct TimerSkill: Skill {
    let name = "Timer"
    let example = "set a timer for 10 minutes"

    let store: TimerStore
    var locale: Locale = .autoupdatingCurrent
    var timeZone: TimeZone = .autoupdatingCurrent

    func canHandle(_ command: Command) -> Bool { TimerRequest(command) != nil }

    func handle(_ command: Command) async -> String {
        guard let request = TimerRequest(command) else { return Self.howLong }
        return await run(request)
    }

    @MainActor
    func run(_ request: TimerRequest) -> String {
        // A timer may be due this very moment; never report it as running.
        store.endDueTimers()
        switch request {
        case .set(let seconds, let label): return set(seconds, label)
        case .list(let target): return list(target)
        case .cancel(let target): return cancel(target)
        }
    }

    static let howLong = String(
        localized: "How long should the timer run? For example: \"set a timer for 10 minutes\".")
    static let none = String(localized: "No timers are running.")

    @MainActor
    private func set(_ seconds: Double?, _ label: String?) -> String {
        guard let seconds else { return Self.howLong }
        do throws(TimerStore.Problem) {
            let timer = try store.set(seconds: seconds, label: label)
            let length = Self.length(timer.duration, locale: locale)
            let end = clock(timer.end)
            guard let label = timer.label else {
                return String(localized: "Timer set for \(length). It ends at \(end).")
            }
            return String(
                localized: "Timer set for \(length): \(label). It ends at \(end).",
                comment: "A length of time, the timer's name, a clock time")
        } catch {
            switch error {
            case .tooShort: return String(localized: "A timer needs at least one second.")
            case .tooLong: return String(localized: "A timer can run for 24 hours at most.")
            case .tooMany:
                return String(localized: "\(TimerStore.maxCount) timers are already running. Cancel one first.")
            }
        }
    }

    @MainActor
    private func list(_ target: TimerTarget) -> String {
        guard !store.timers.isEmpty else { return Self.none }
        let found = Self.matches(target, in: store.timers)
        let shown = found.isEmpty ? store.timers : found
        let lines = shown.map { timer in
            let left = Self.length(store.remaining(timer), locale: locale)
            return String(
                localized: "\(left) left on \(Self.describe(timer, locale: locale)).",
                comment: "A length of time, then which timer, e.g. the pasta timer")
        }
        return ((found.isEmpty ? [missing(target)] : []) + lines).joined(separator: "\n")
    }

    @MainActor
    private func cancel(_ target: TimerTarget) -> String {
        let running = store.timers
        guard !running.isEmpty else { return Self.none }
        let found = Self.matches(target, in: running)
        if found.isEmpty { return missing(target) }
        if target == .all, found.count > 1 {
            store.cancel(found)
            return String(localized: "Cancelled all \(found.count) timers.")
        }
        guard found.count == 1, target != .unclear else {
            let names = found.map { Self.describe($0, locale: locale) }.formatted(.list(type: .and).locale(locale))
            return String(
                localized: "Which one? Running: \(names). Say \"cancel all timers\" for all of them.",
                comment: "A list of timers, e.g. the pasta timer and the tea timer")
        }
        store.cancel(found)
        return String(
            localized: "Cancelled \(Self.describe(found[0], locale: locale)).", comment: "e.g. the pasta timer")
    }

    private func missing(_ target: TimerTarget) -> String {
        let name =
            switch target {
            case .label(let label): label
            case .duration(let seconds): Self.length(seconds, locale: locale)
            case .any, .all, .unclear: ""
            }
        return String(localized: "No running timer matches \"\(name)\".")
    }

    private func clock(_ date: Date) -> String {
        // With seconds, "ends at 14:05" would be up to a minute off, which does not matter here.
        date.formatted(Date.FormatStyle(date: .omitted, time: .shortened, locale: locale, timeZone: timeZone))
    }

    /// The timers `target` means. More than one is for the user to decide.
    static func matches(_ target: TimerTarget, in timers: [RunningTimer]) -> [RunningTimer] {
        switch target {
        case .any, .all, .unclear: return timers
        case .duration(let seconds):
            let same = timers.filter { $0.duration == seconds.rounded() }
            // Two alike cannot be told apart by name: the unnamed one that ends first.
            return Array((same.filter { $0.label == nil } + same).prefix(1))
        case .label(let label):
            let wanted = SpokenWords(label).words
            let named = timers.map { (timer: $0, words: SpokenWords($0.label ?? "").words) }
            let exact = named.filter { $0.words == wanted }
            if !exact.isEmpty { return exact.map(\.timer) }
            // "pasta" for "pasta water", and "laundry" within "scrap laundry".
            return named.filter { !$0.words.isEmpty }
                .filter { Set($0.words).isSubset(of: wanted) || Set(wanted).isSubset(of: $0.words) }
                .map(\.timer)
        }
    }

    /// "the pasta timer", or "the timer for 10 minutes".
    static func describe(_ timer: RunningTimer, locale: Locale) -> String {
        if let label = timer.label { return String(localized: "the \(label) timer", comment: "The timer's name") }
        return String(localized: "the timer for \(length(timer.duration, locale: locale))")
    }

    /// "1 hour, 15 minutes". Rounded up, so a running timer never has "0 seconds" left.
    static func length(_ seconds: TimeInterval, locale: Locale) -> String {
        Duration.seconds(seconds.rounded(.up))
            .formatted(.units(allowed: [.hours, .minutes, .seconds], width: .wide).locale(locale))
    }
}
