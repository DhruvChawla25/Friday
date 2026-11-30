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
///
/// Not AEDeterminePermissionToAutomateTarget: it hung indefinitely for
/// Spotify, which ignores raw Apple Events and only answers ones sent by
/// AppleScript. So:
/// - the silent check sends a harmless raw event (core/getd, no object) that
///   never prompts and always honours its timeout; an app that doesn't reply
///   but was connected before is treated as granted, and the real read's own
///   error then says otherwise;
/// - Connect runs a tiny real AppleScript, which is what makes macOS show
///   "Friday wants to control …".
enum AppleEventAccess: Equatable, Sendable {
    case granted, notDetermined, denied, notRunning

    /// kAEDoNotPromptForUserConsent: answer -1744 instead of prompting.
    private static let doNotPrompt = NSAppleEventDescriptor.SendOptions(rawValue: 0x0002_0000)

    /// An error from the app itself (it doesn't understand the empty request)
    /// still means macOS let the event through.
    static func status(_ code: Int) -> AppleEventAccess {
        switch code {
        case -1743: .denied  // errAEEventNotPermitted
        case -1744, -1712: .notDetermined  // would need consent; timed out
        case -600, -609: .notRunning  // procNotFound, connectionInvalid
        default: .granted
        }
    }

    /// Silent result, given whether the user connected this app before:
    /// no reply (-1712) is "granted" only for an app connected before.
    static func silentStatus(_ code: Int, connectedBefore: Bool) -> AppleEventAccess {
        code == -1712 ? (connectedBefore ? .granted : .notDetermined) : status(code)
    }

    private static func connectedKey(_ bundleID: String) -> String { "MediaConnected.\(bundleID)" }

    /// The silent check, for every refresh: never prompts, at most 1.5 s.
    static func checkSilently(bundleID: String) async -> AppleEventAccess {
        let connected = UserDefaults.standard.bool(forKey: connectedKey(bundleID))
        let code = await Task.detached(priority: .userInitiated) { () -> Int in
            let event = NSAppleEventDescriptor(
                eventClass: AEEventClass(kAECoreSuite), eventID: AEEventID(kAEGetData),
                targetDescriptor: NSAppleEventDescriptor(bundleIdentifier: bundleID),
                returnID: AEReturnID(kAutoGenerateReturnID), transactionID: AETransactionID(kAnyTransactionID))
            do {
                _ = try event.sendEvent(options: [.waitForReply, doNotPrompt], timeout: 1.5)
                return 0
            } catch let error as NSError {
                return error.code
            }
        }.value
        return code == 0 ? .granted : silentStatus(code, connectedBefore: connected)
    }

    /// For a Connect button: runs `script` (a harmless read such as "get
    /// player state"), which shows "Friday wants to control …", and waits for
    /// the answer. nil when already asking for this app, so repeated clicks
    /// don't stack prompts.
    static func checkAsking(bundleID: String, script: String) async -> AppleEventAccess? {
        guard Asking.shared.begin(bundleID) else { return nil }
        defer { Asking.shared.end(bundleID) }
        let result: AppleEventAccess
        switch await AppleScriptRunner.run(script) {
        case .success: result = .granted
        case .failure(let failure): result = status(failure.code)
        }
        UserDefaults.standard.set(result == .granted, forKey: connectedKey(bundleID))
        return result
    }

    /// The read itself was refused: forget "connected before".
    static func forget(bundleID: String) {
        UserDefaults.standard.removeObject(forKey: connectedKey(bundleID))
    }

    /// Bundle IDs with a prompt on screen.
    private final class Asking: @unchecked Sendable {
        static let shared = Asking()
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
