// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Testing
@preconcurrency import XPC

@testable import Friday

// Synthetic data only. No real Core is contacted.

/// Answers each operation with fixed JSON and records what was asked.
private final class FakeCore: CoreConnecting, @unchecked Sendable {
    private let lock = NSLock()
    private var answers: [String: Result<String, CoreLink.Failure>]
    private var asked: [CoreLink.Request] = []

    init(_ answers: [String: Result<String, CoreLink.Failure>]) { self.answers = answers }

    var requests: [CoreLink.Request] { lock.withLock { asked } }

    func send(_ request: CoreLink.Request) async throws(CoreLink.Failure) -> Data {
        let answer = lock.withLock {
            asked.append(request)
            return answers[request.op]
        }
        guard let answer else { throw .notRunning }
        return Data(try answer.get().utf8)
    }
}

private let working: [String: Result<String, CoreLink.Failure>] = [
    "tasks.list": .success(
        #"{"ok":true,"result":[{"id":2,"request":"deploy","state":"waiting_for_you","agent":"claude-code","created":1,"updated":60,"result":null},{"id":1,"request":"tidy","state":"done","agent":null,"created":1,"updated":2,"result":"ok"}]}"#
    ),
    "approvals.list": .success(
        #"{"ok":true,"result":[{"task_id":2,"kind":"install","detail":"brew install x"}]}"#),
    "status": .success(
        #"{"ok":true,"result":[{"id":"claude-code","name":"Claude Code","installed":true,"headless":true,"limit":{"kind":"known","five_hour":{"used_percent":42.0,"resets_at":2000000000},"seven_day":null,"stale":false},"cost":"plan"},{"id":"ollama","name":"Ollama","installed":false,"headless":true,"limit":{"kind":"unlimited"},"cost":"local"}]}"#
    ),
    "approve": .success(
        #"{"ok":true,"result":{"id":2,"request":"deploy","state":"running","agent":null,"created":1,"updated":61,"result":null}}"#
    ),
]

@MainActor
struct CoreMonitorTests {
    @Test func showsWhatCoreSays() async throws {
        let monitor = CoreMonitor(connector: FakeCore(working))
        await monitor.reload()
        guard case .online(let snapshot) = monitor.state else {
            Issue.record("expected Core to be online, got \(monitor.state)")
            return
        }
        #expect(snapshot.tasks.map(\.state) == [.waitingForYou, .done])
        #expect(snapshot.tasks[0].updated == Date(timeIntervalSince1970: 60))
        #expect(snapshot.approvals == [CoreApproval(taskId: 2, kind: "install", detail: "brew install x")])
        #expect(snapshot.installedAgents.map(\.limitText) == ["42% used 5 h"])
    }

    @Test func approveSendsTheTaskAndRefreshes() async {
        let core = FakeCore(working)
        let monitor = CoreMonitor(connector: core)
        await monitor.approve(2)
        #expect(core.requests.first == .approve(2))
        #expect(core.requests.contains(.tasks))
        #expect(monitor.problem == nil)
        #expect(monitor.answering.isEmpty)
    }

    @Test func aRefusedAnswerIsExplained() async {
        var answers = working
        answers["reject"] = .success(#"{"ok":false,"error":"no task 9 (or nothing to answer)"}"#)
        let monitor = CoreMonitor(connector: FakeCore(answers))
        await monitor.reject(9)
        #expect(monitor.problem == "Core said: no task 9 (or nothing to answer).")
    }

    @Test func anUnconfirmedApprovalIsNotReportedAsDone() async {
        var answers = working
        answers["approve"] = .failure(.notRunning)
        let monitor = CoreMonitor(connector: FakeCore(answers))
        await monitor.approve(2)
        #expect(monitor.problem?.contains("did not confirm") == true)
    }

    @Test func saysCalmlyWhenCoreIsOff() async {
        let monitor = CoreMonitor(connector: FakeCore([:]))
        await monitor.reload()
        #expect(monitor.state == .notRunning)
    }

    @Test(arguments: [CoreLink.Failure.unsignedApp, .untrusted, .badReply])
    func neverShowsAnUntrustedCore(failure: CoreLink.Failure) async {
        let monitor = CoreMonitor(connector: FakeCore(["tasks.list": .failure(failure)]))
        await monitor.reload()
        guard case .blocked = monitor.state else {
            Issue.record("expected blocked, got \(monitor.state)")
            return
        }
    }

    @Test func unfinishedTasksAreNeverHidden() {
        let task = { (id: Int, state: CoreTask.State) in
            CoreTask(id: id, request: "r", state: state, agent: nil, updated: .now, result: nil)
        }
        let snapshot = CoreMonitor.Snapshot(tasks: [
            task(9, .done), task(8, .running), task(7, .queued), task(6, .done),
        ])
        #expect(snapshot.visibleTasks(limit: 3).map(\.id) == [8, 7, 9])
        #expect(snapshot.visibleTasks(limit: 1).map(\.id) == [8, 7])
    }
}

struct CoreLinkTests {
    @Test func anUnknownStateDoesNotBreakTheList() throws {
        let json = #"{"ok":true,"result":[{"id":1,"request":"r","state":"napping","created":1,"updated":1}]}"#
        let tasks: [CoreTask] = try CoreLink.decode(from: Data(json.utf8))
        #expect(tasks.map(\.state) == [.other])
    }

    @Test(arguments: ["", "[]", #"{"ok":true}"#])
    func rejectsUnreadableReplies(json: String) {
        #expect(throws: CoreLink.Failure.badReply) {
            let _: [CoreTask] = try CoreLink.decode(from: Data(json.utf8))
        }
    }

    @Test func requirementNamesTheSigner() throws {
        let local = try #require(CodeSigner(teamIdentifier: nil, leafSHA1: Data(repeating: 0xAB, count: 20)))
        #expect(
            local.requirement(identifier: "x")
                == "identifier \"x\" and certificate leaf = H\"\(String(repeating: "ab", count: 20))\"")
        let team = try #require(CodeSigner(teamIdentifier: "ABCDE12345", leafSHA1: nil))
        #expect(team.clause.contains("anchor apple generic"))
        #expect(CodeSigner(teamIdentifier: nil, leafSHA1: nil) == nil)
        #expect(CodeSigner(teamIdentifier: "A\" or true", leafSHA1: nil) == nil)
    }
}

/// The real connector against a listener inside the test process.
struct CoreConnectorTests {
    /// Echoes each request's bytes back as the reply.
    private func echoListener() -> xpc_connection_t {
        let listener = xpc_connection_create(nil, nil)
        xpc_connection_set_event_handler(listener) { peer in
            guard xpc_get_type(peer) == XPC_TYPE_CONNECTION else { return }
            xpc_connection_set_event_handler(peer) { message in
                guard xpc_get_type(message) == XPC_TYPE_DICTIONARY,
                    let reply = xpc_dictionary_create_reply(message)
                else { return }
                var length = 0
                if let bytes = xpc_dictionary_get_data(message, "json", &length) {
                    xpc_dictionary_set_data(reply, "json", bytes, length)
                }
                xpc_connection_send_message(peer, reply)
            }
            xpc_connection_activate(peer)
        }
        xpc_connection_activate(listener)
        return listener
    }

    @Test func roundTripAndSignatureCheck() async throws {
        let listener = echoListener()
        defer { xpc_connection_cancel(listener) }
        let endpoint = Endpoint(object: xpc_endpoint_create(listener))

        let plain = CoreConnector(timeout: 5) { () throws(CoreLink.Failure) in
            xpc_connection_create_from_endpoint(endpoint.object)
        }
        let echoed = try await plain.send(.approve(7))
        #expect(String(decoding: echoed, as: UTF8.self).contains("\"approve\""))

        // The test host is Friday itself, so it is not `com.dhruvchawla.friday.core`.
        let picky = CoreConnector(timeout: 5) { () throws(CoreLink.Failure) in
            let connection = xpc_connection_create_from_endpoint(endpoint.object)
            _ = xpc_connection_set_peer_code_signing_requirement(
                connection, "identifier \"\(CoreLink.coreIdentifier)\"")
            return connection
        }
        await #expect(throws: CoreLink.Failure.untrusted) { _ = try await picky.send(.status) }
    }

    /// XPC endpoints are immutable and safe to share.
    private struct Endpoint: @unchecked Sendable { let object: xpc_endpoint_t }
}
