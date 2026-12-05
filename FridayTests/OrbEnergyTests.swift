// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import AppKit
import Testing

@testable import Friday

struct OrbEnergyTests {
    @Test func idleOrbRunsAtTwentyFrames() {
        #expect(OrbAnimation.frameRate(isWorking: false) == 20)
        #expect(OrbAnimation.frameRate(isWorking: true) == 30)
    }

    @Test func pausesWhenNobodyCanSeeIt() {
        #expect(!OrbAnimation.isPaused(hidden: false, screenOff: false))
        #expect(OrbAnimation.isPaused(hidden: true, screenOff: false))
        #expect(OrbAnimation.isPaused(hidden: false, screenOff: true))
    }

    @Test func cachedGeometryMatchesAFreshBuild() {
        let fresh = RibbonModel.quads(segments: 48)
        let cached = RibbonModel.cachedQuads(segments: 48)
        #expect(cached.count == fresh.count)
        #expect(zip(cached, fresh).allSatisfy { $0.corners == $1.corners && $0.normal == $1.normal && $0.t == $1.t })
        // A different segment count gets its own geometry.
        #expect(RibbonModel.cachedQuads(segments: 12).count == 12)
    }
}

@MainActor
struct RibbonFramesTests {
    @Test func idleLoopPlaysAtTwentyFrames() {
        // Two 9 s turns at 20 fps use every one of the 360 frames.
        let idle = RibbonFrames.indices(count: 360, duration: 18, frameRate: 20)
        #expect(idle == Array(0..<360))
        // Working: two 2.5 s turns at 30 fps, evenly spread.
        let working = RibbonFrames.indices(count: 360, duration: 5, frameRate: 30)
        #expect(working.count == 150)
        #expect(working.first == 0 && working.last! < 360)
        #expect(zip(working, working.dropFirst()).allSatisfy { $0 < $1 })
    }

    @Test func rendersDistinctFramesAtTheRequestedSize() throws {
        let frames = RibbonFrames.render(segments: 12, side: 36, scale: 2, count: 8)
        #expect(frames.count == 8)
        let first = try #require(frames.first)
        #expect(first.width == 72 && first.height == 72)
        #expect(first.dataProvider?.data as Data? != frames[2].dataProvider?.data as Data?)
    }
}

@MainActor
struct RibbonLayerViewTests {
    @Test func spinsWhenPlayingAndHoldsStillWhenPaused() throws {
        let view = RibbonLayerView(segments: 12)
        view.frame = CGRect(x: 0, y: 0, width: 36, height: 36)
        view.layout()
        let layer = try #require(view.layer)
        #expect(layer.contents != nil)
        let spin = try #require(layer.animation(forKey: "ribbon") as? CAKeyframeAnimation)
        #expect(spin.duration == 18)
        #expect(spin.repeatCount == .infinity)
        #expect(spin.values?.count == 360)

        view.configure(period: 9, frameRate: 20, playing: false)
        #expect(layer.animation(forKey: "ribbon") == nil)
        #expect(layer.contents != nil)
    }
}
