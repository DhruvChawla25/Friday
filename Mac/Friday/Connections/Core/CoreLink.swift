// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation

/// What Friday Core (`fridayd`) and the app say to each other: small JSON
/// messages over local XPC. Mirrors `core/src/link.rs`; see docs/CORE_LINK.md.
enum CoreLink {
    static let machServiceName = "com.dhruvchawla.friday.core"
    /// Friday only accepts answers from a program signed with this identifier.
    static let coreIdentifier = "com.dhruvchawla.friday.core"
    static let maxReplyBytes = 4 * 1024 * 1024

    enum Failure: Error, Equatable {
        /// Core is off, not installed, or stopped answering.
        case notRunning
        /// This copy of Friday has no signer, so the two cannot check each other.
        case unsignedApp
        /// Something answered, but it is not the Core that belongs to this app.
        case untrusted
        /// The answer could not be read.
        case badReply
        /// Core understood and said no, for example "no task 9".
        case refused(String)
    }

    struct Request: Encodable, Equatable, Sendable {
        var op: String
        var id: Int?
        var request: String?
        var skill: String?
        var args: [String: BrainAnswer.Argument]?

        static let status = Request(op: "status")
        static let tasks = Request(op: "tasks.list")
        static let approvals = Request(op: "approvals.list")
        static func approve(_ id: Int) -> Request { Request(op: "approve", id: id) }
        static func reject(_ id: Int) -> Request { Request(op: "reject", id: id) }
        /// What does this message mean? Answered by the local model.
        static func ask(_ text: String) -> Request { Request(op: "ask", request: text) }
        /// Something on this Mac the sandbox keeps from the app, e.g. the volume.
        static func act(_ skill: String, _ args: [String: BrainAnswer.Argument]) -> Request {
            Request(op: "act", skill: skill, args: args)
        }
        static func add(_ text: String) -> Request { Request(op: "tasks.add", request: text) }
    }

    private struct Reply<Result: Decodable>: Decodable {
        var ok: Bool
        var result: Result?
        var error: String?
    }

    static func decode<Result: Decodable>(_ type: Result.Type = Result.self, from data: Data) throws(Failure) -> Result
    {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        decoder.dateDecodingStrategy = .secondsSince1970
        guard let reply = try? decoder.decode(Reply<Result>.self, from: data) else { throw .badReply }
        guard reply.ok else { throw .refused(reply.error ?? "Core refused") }
        guard let result = reply.result else { throw .badReply }
        return result
    }
}

struct CoreTask: Decodable, Equatable, Identifiable, Sendable {
    /// A state this app does not know yet (a newer Core) shows as `.other`.
    enum State: String, Decodable, Sendable {
        case queued, planning, running, checking, done, failed, cancelled, other
        case waitingForYou = "waiting_for_you"

        init(from decoder: any Decoder) throws {
            self = State(rawValue: try decoder.singleValueContainer().decode(String.self)) ?? .other
        }

        var isFinished: Bool { self == .done || self == .failed || self == .cancelled }

        var label: String {
            switch self {
            case .queued: "Queued"
            case .planning: "Planning"
            case .waitingForYou: "Waiting for you"
            case .running: "Running"
            case .checking: "Checking"
            case .done: "Done"
            case .failed: "Failed"
            case .cancelled: "Cancelled"
            case .other: "Unknown"
            }
        }
    }

    var id: Int
    var request: String
    var state: State
    var agent: String?
    var updated: Date
    var result: String?
}

/// Something Core will not do until you say yes.
struct CoreApproval: Decodable, Equatable, Sendable {
    var taskId: Int
    var kind: String
    var detail: String
}

/// One AI Core knows about.
struct CoreAgent: Decodable, Equatable, Identifiable, Sendable {
    struct Window: Decodable, Equatable, Sendable {
        /// 0…100.
        var usedPercent: Double
        var resetsAt: Date?
    }

    struct Limit: Decodable, Equatable, Sendable {
        var kind: String
        var fiveHour: Window?
        var sevenDay: Window?
        var stale: Bool?
    }

    var id: String
    var name: String
    var installed: Bool
    var limit: Limit
    var cost: String

    /// "42% used 5 h · 10% used 7 d", "No limit", or how it is paid for.
    var limitText: String {
        switch limit.kind {
        case "unlimited": return "No limit"
        case "known":
            var parts: [String] = []
            if let window = limit.fiveHour {
                parts.append(UsageFormat.percentUsed(window.usedPercent / 100) + " 5 h")
            }
            if let window = limit.sevenDay {
                parts.append(UsageFormat.percentUsed(window.usedPercent / 100) + " 7 d")
            }
            guard !parts.isEmpty else { return "Limit unknown" }
            return parts.joined(separator: " · ") + (limit.stale == true ? " (old)" : "")
        default: return cost == "free-tier" ? "Free tier, limit unknown" : "Limit unknown"
        }
    }

    /// The fuller of the two windows, for the bar.
    var usedFraction: Double? {
        [limit.fiveHour, limit.sevenDay].compactMap { $0?.usedPercent }.max().map { $0 / 100 }
    }
}
