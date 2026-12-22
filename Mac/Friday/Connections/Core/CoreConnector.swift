// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import CryptoKit
import Foundation
import Security
import XPC

/// Sends one message to Core and returns its answer. Tests use a fake.
protocol CoreConnecting: Sendable {
    func send(_ request: CoreLink.Request) async throws(CoreLink.Failure) -> Data
}

/// The real link: local XPC to Core's Mach service. No networking API.
///
/// Uses libxpc directly rather than `NSXPCConnection`, because Core is written
/// in Rust and cannot speak Foundation's private message format.
final class CoreConnector: CoreConnecting, @unchecked Sendable {
    // @unchecked: `connection` is only touched under `lock`; libxpc's own calls are thread-safe.
    private let lock = NSLock()
    private var connection: xpc_connection_t?
    private let open: @Sendable () throws(CoreLink.Failure) -> xpc_connection_t
    private let queue = DispatchQueue(label: "com.dhruvchawla.friday.core-link")
    private let timeout: TimeInterval

    /// Connects to the installed Core, which must be signed by whoever signed this app.
    convenience init(timeout: TimeInterval = 10) {
        self.init(timeout: timeout) { () throws(CoreLink.Failure) in
            guard let signer = CodeSigner.current else { throw .unsignedApp }
            let connection = xpc_connection_create_mach_service(CoreLink.machServiceName, nil, 0)
            let rule = signer.requirement(identifier: CoreLink.coreIdentifier)
            guard xpc_connection_set_peer_code_signing_requirement(connection, rule) == 0 else {
                // libxpc wants every connection activated before it is let go.
                xpc_connection_set_event_handler(connection) { _ in }
                xpc_connection_activate(connection)
                xpc_connection_cancel(connection)
                throw .untrusted
            }
            return connection
        }
    }

    /// `open` makes a connection that is not active yet. Tests connect to an in-process listener.
    init(timeout: TimeInterval, open: @escaping @Sendable () throws(CoreLink.Failure) -> xpc_connection_t) {
        self.timeout = timeout
        self.open = open
    }

    deinit {
        if let connection { xpc_connection_cancel(connection) }
    }

    func send(_ request: CoreLink.Request) async throws(CoreLink.Failure) -> Data {
        guard let body = try? JSONEncoder().encode(request) else { throw .badReply }
        let connection = try current()
        let message = xpc_dictionary_create(nil, nil, 0)
        body.withUnsafeBytes { bytes in
            if let base = bytes.baseAddress { xpc_dictionary_set_data(message, "json", base, bytes.count) }
        }
        let answer: Result<Data, CoreLink.Failure> = await withCheckedContinuation { continuation in
            let once = ResumeOnce(continuation)
            queue.asyncAfter(deadline: .now() + timeout) { once.resume(.failure(.notRunning)) }
            xpc_connection_send_message_with_reply(connection, message, queue) { reply in
                once.resume(Self.read(reply))
            }
        }
        // A failed connection may be dead for good; the next message opens a new one.
        if case .failure = answer { drop(connection) }
        return try answer.get()
    }

    private func current() throws(CoreLink.Failure) -> xpc_connection_t {
        lock.lock()
        defer { lock.unlock() }
        if let connection { return connection }
        let new = try open()
        // Errors also arrive as the reply to each message, which is where they are handled.
        xpc_connection_set_event_handler(new) { _ in }
        xpc_connection_activate(new)
        connection = new
        return new
    }

    private func drop(_ failed: xpc_connection_t) {
        lock.withLock {
            guard let connection, xpc_equal(connection, failed) else { return }
            self.connection = nil
            xpc_connection_cancel(connection)
        }
    }

    private static func read(_ reply: xpc_object_t) -> Result<Data, CoreLink.Failure> {
        if xpc_get_type(reply) == XPC_TYPE_ERROR {
            return .failure(xpc_equal(reply, XPC_ERROR_PEER_CODE_SIGNING_REQUIREMENT) ? .untrusted : .notRunning)
        }
        var length = 0
        guard xpc_get_type(reply) == XPC_TYPE_DICTIONARY,
            let bytes = xpc_dictionary_get_data(reply, "json", &length), length <= CoreLink.maxReplyBytes
        else { return .failure(.badReply) }
        return .success(Data(bytes: bytes, count: length))
    }
}

/// Who signed this copy of Friday. Core must be signed by the same.
struct CodeSigner: Equatable, Sendable {
    /// The part of a code-signing requirement that names the signer.
    let clause: String

    /// An Apple-issued certificate is named by team, a local one by its exact fingerprint.
    init?(teamIdentifier: String?, leafSHA1: Data?) {
        if let teamIdentifier, !teamIdentifier.isEmpty, teamIdentifier.allSatisfy(\.isLetterOrDigit) {
            clause = "anchor apple generic and certificate leaf[subject.OU] = \"\(teamIdentifier)\""
        } else if let leafSHA1, leafSHA1.count == 20 {
            clause = "certificate leaf = H\"\(leafSHA1.map { String(format: "%02x", $0) }.joined())\""
        } else {
            return nil
        }
    }

    func requirement(identifier: String) -> String { "identifier \"\(identifier)\" and \(clause)" }

    /// Nil for unsigned and ad-hoc builds (Debug and the DMG from CI): anyone
    /// could make one, so there is nothing to check against.
    static let current: CodeSigner? = {
        var code: SecCode?
        var staticCode: SecStaticCode?
        var info: CFDictionary?
        guard SecCodeCopySelf([], &code) == errSecSuccess, let code,
            SecCodeCopyStaticCode(code, [], &staticCode) == errSecSuccess, let staticCode,
            SecCodeCopySigningInformation(staticCode, SecCSFlags(rawValue: kSecCSSigningInformation), &info)
                == errSecSuccess,
            let info = info as? [CFString: Any]
        else { return nil }
        let certificates = info[kSecCodeInfoCertificates] as? [SecCertificate]
        return CodeSigner(
            teamIdentifier: info[kSecCodeInfoTeamIdentifier] as? String,
            leafSHA1: certificates?.first.map { SecCertificateCopyData($0) as Data }.map(sha1))
    }()

    /// The requirement language names certificates by SHA-1, so there is no choice of hash here.
    private static func sha1(_ data: Data) -> Data { Data(Insecure.SHA1.hash(data: data)) }
}

extension Character {
    fileprivate var isLetterOrDigit: Bool { isASCII && (isLetter || isNumber) }
}
