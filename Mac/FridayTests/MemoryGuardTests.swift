// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import Foundation
import Testing

@testable import Friday

struct MemoryGuardTests {
    let now = Date(timeIntervalSince1970: 1_000_000)
    let mb: UInt64 = 1 << 20

    @Test func normalUseDoesNothing() {
        #expect(MemoryGuard.decide(footprint: 100 * mb, warned: false, lastRestart: nil, now: now) == .none)
    }

    @Test func warnsOnceAboveNormal() {
        #expect(MemoryGuard.decide(footprint: 800 * mb, warned: false, lastRestart: nil, now: now) == .warn)
        #expect(MemoryGuard.decide(footprint: 800 * mb, warned: true, lastRestart: nil, now: now) == .none)
    }

    @Test func restartsPastTheLimit() {
        #expect(MemoryGuard.decide(footprint: 2048 * mb, warned: true, lastRestart: nil, now: now) == .restart)
        let longAgo = now.addingTimeInterval(-3600)
        #expect(MemoryGuard.decide(footprint: 2048 * mb, warned: true, lastRestart: longAgo, now: now) == .restart)
    }

    @Test func quitsInsteadOfLoopingRestarts() {
        let recent = now.addingTimeInterval(-120)
        #expect(MemoryGuard.decide(footprint: 2048 * mb, warned: false, lastRestart: recent, now: now) == .quit)
    }

    @Test func readsItsOwnFootprint() {
        let bytes = MemoryGuard.footprint()
        #expect(bytes != nil)
        #expect((bytes ?? 0) > 1 * mb)
    }

    @Test func limitIsFarBelowAnyMac() {
        #expect(MemoryGuard.limitBytes < 4096 * mb)
        #expect(MemoryGuard.warnBytes < MemoryGuard.limitBytes)
    }
}
