// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Carbon
import Foundation

/// Runs AppleScript (Apple Events to Spotify and Chrome) on one background
/// queue, so a slow or hung app can never freeze Friday's interface.
/// NSAppleScript is not thread-safe, so every script runs on the same queue.
enum AppleScriptRunner {
    struct Failure: Error, Equatable, Sendable {
        var code: Int
        var message: String
        /// macOS refused: the user has not allowed Friday to control this app.
        var isPermissionDenied: Bool { code == -1743 || code == -1744 }
    }

    private static let queue = DispatchQueue(label: "com.dhruvchawla.friday.applescript", qos: .userInitiated)

    /// Runs `source` and returns its result as text.
    static func run(_ source: String) async -> Result<String, Failure> {
        await withCheckedContinuation { continuation in
            queue.async {
                var error: NSDictionary?
                let result = NSAppleScript(source: source)?.executeAndReturnError(&error)
                if let error {
                    let code = (error[NSAppleScript.errorNumber] as? Int) ?? -1
                    let message = (error[NSAppleScript.errorMessage] as? String) ?? ""
                    continuation.resume(returning: .failure(Failure(code: code, message: message)))
                } else {
                    continuation.resume(returning: .success(result?.stringValue ?? ""))
                }
            }
        }
    }
}

/// Whether Friday may send Apple Events to an app (System Settings →
/// Privacy & Security → Automation).
enum AppleEventAccess: Equatable, Sendable {
    case granted, notDetermined, denied, notRunning

    /// Asking shows the system prompt once and blocks, so call it off the main actor.
    static func check(bundleID: String, askIfNeeded: Bool) -> AppleEventAccess {
        var address = AEAddressDesc()
        let status: OSStatus = bundleID.withCString { pointer in
            guard AECreateDesc(DescType(typeApplicationBundleID), pointer, strlen(pointer), &address) == noErr else {
                return OSStatus(procNotFound)
            }
            defer { AEDisposeDesc(&address) }
            return AEDeterminePermissionToAutomateTarget(&address, typeWildCard, typeWildCard, askIfNeeded)
        }
        switch Int(status) {
        case Int(noErr): return .granted
        case -1743: return .denied
        case Int(procNotFound): return .notRunning
        default: return .notDetermined
        }
    }

    /// The silent check (no prompt), given up after `timeout`. macOS can block
    /// AEDeterminePermissionToAutomateTarget indefinitely (seen with Chrome
    /// after an ad-hoc rebuild), and a blocked check used to stall every media
    /// refresh. A blocked thread can't be cancelled, so while one check for an
    /// app is still stuck no second one starts. nil = no answer in time.
    static func checkSilently(bundleID: String, timeout: Duration = .milliseconds(1500)) async -> AppleEventAccess? {
        guard InFlight.shared.begin(bundleID) else { return nil }
        return await withCheckedContinuation { continuation in
            let once = Once(continuation)
            DispatchQueue.global(qos: .userInitiated).async {
                let result = check(bundleID: bundleID, askIfNeeded: false)
                InFlight.shared.end(bundleID)
                once.resume(result)
            }
            let (seconds, attoseconds) = timeout.components
            let delay = Double(seconds) + Double(attoseconds) / 1e18
            DispatchQueue.global().asyncAfter(deadline: .now() + delay) { once.resume(nil) }
        }
    }

    /// The prompting check ("Friday wants to control …"), for a Connect
    /// button. Waits for the user's answer; nil when a check for this app is
    /// already running, so repeated clicks don't pile up stuck threads.
    static func checkAsking(bundleID: String) async -> AppleEventAccess? {
        guard InFlight.shared.begin(bundleID) else { return nil }
        return await Task.detached(priority: .userInitiated) {
            defer { InFlight.shared.end(bundleID) }
            return check(bundleID: bundleID, askIfNeeded: true)
        }.value
    }

    /// Resumes a continuation exactly once: by the answer or by the timeout.
    private final class Once: @unchecked Sendable {
        private let lock = NSLock()
        private var continuation: CheckedContinuation<AppleEventAccess?, Never>?

        init(_ continuation: CheckedContinuation<AppleEventAccess?, Never>) { self.continuation = continuation }

        func resume(_ value: AppleEventAccess?) {
            lock.lock()
            let pending = continuation
            continuation = nil
            lock.unlock()
            pending?.resume(returning: value)
        }
    }

    /// Bundle IDs whose silent check is still running.
    private final class InFlight: @unchecked Sendable {
        static let shared = InFlight()
        private let lock = NSLock()
        private var ids: Set<String> = []

        func begin(_ id: String) -> Bool {
            lock.lock()
            defer { lock.unlock() }
            return ids.insert(id).inserted
        }

        func end(_ id: String) {
            lock.lock()
            ids.remove(id)
            lock.unlock()
        }
    }
}
