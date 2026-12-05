// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import CoreGraphics
import Foundation
import Testing

@testable import Friday

struct OrbPlacementTests {
    let visible = CGRect(x: 0, y: 0, width: 1440, height: 870)
    let size = CGSize(width: 58, height: 58)

    @Test func defaultsToTopRightWhenNothingIsBusy() {
        let point = OrbPlacement.automaticOrigin(visible: visible, size: size, busy: [])
        #expect(point == CGPoint(x: 1440 - 14 - 58, y: 870 - 14 - 58))
    }

    @Test func avoidsBrowserToolbarAcrossTheTopWithoutUsingTheBottom() {
        let browser = CGRect(x: 0, y: 0, width: 1440, height: 870)
        let busy = OrbPlacement.busyZones(windows: [browser], isDesktop: false, visible: visible)
        let point = OrbPlacement.automaticOrigin(visible: visible, size: size, busy: busy)
        #expect(point == OrbPlacement.origin(of: .rightMiddle, in: visible, size: size))
        #expect(point.y > visible.minY + OrbPlacement.margin)
    }

    @Test func topCenterIsUsedWhenBothCornersAreBusy() {
        let left = CGRect(x: 0, y: 0, width: 500, height: 870)
        let right = CGRect(x: 940, y: 0, width: 500, height: 870)
        let busy = OrbPlacement.busyZones(windows: [left, right], isDesktop: false, visible: visible)
        let point = OrbPlacement.automaticOrigin(visible: visible, size: size, busy: busy)
        #expect(point == OrbPlacement.origin(of: .topCenter, in: visible, size: size))
        #expect(point == CGPoint(x: 720 - 29, y: 870 - 14 - 58))
    }

    @Test func noFreeAnchorPicksTheLeastBusyTopAnchor() {
        func orbRect(_ anchor: OrbPlacement.Anchor) -> CGRect {
            CGRect(origin: OrbPlacement.origin(of: anchor, in: visible, size: size), size: size)
        }
        // Every anchor is fully covered except for a small sliver over top-left,
        // and the whole top edge right of top-left is busy, so there is no gap.
        let topLeft = orbRect(.topLeft)
        let topBand = CGRect(x: topLeft.maxX, y: topLeft.minY - 10, width: visible.width, height: 200)
        let busy =
            [OrbPlacement.Anchor.topRight, .topCenter, .rightMiddle, .leftMiddle].map {
                orbRect($0).insetBy(dx: -10, dy: -10)
            } + [CGRect(x: topLeft.minX, y: topLeft.minY, width: 5, height: 5), topBand]
        let point = OrbPlacement.automaticOrigin(visible: visible, size: size, busy: busy)
        #expect(point == OrbPlacement.origin(of: .topLeft, in: visible, size: size))
    }

    /// Windows whose title bars cover every anchor, used by the open-spot tests:
    /// a tall window on each side and one lower window across the middle.
    private func layout(leftEnd: CGFloat, rightStart: CGFloat, extra: [CGRect] = []) -> [CGRect] {
        let busy = OrbPlacement.busyZones(
            windows: [
                CGRect(x: 0, y: 0, width: leftEnd, height: 870),
                CGRect(x: rightStart, y: 0, width: 1440 - rightStart, height: 870),
                CGRect(x: 0, y: 0, width: 1440, height: 470),  // title bar across both middles
            ] + extra, isDesktop: false, visible: visible)
        for anchor in OrbPlacement.Anchor.allCases {
            let rect = CGRect(origin: OrbPlacement.origin(of: anchor, in: visible, size: size), size: size)
            #expect(busy.contains { $0.intersects(rect) }, "\(anchor) should be busy in this layout")
        }
        return busy
    }

    @Test func picksTheFreeGapBetweenTwoWindows() {
        // Gap from x 400 to 560 on the top edge, away from every anchor.
        let busy = layout(leftEnd: 400, rightStart: 560)
        let point = OrbPlacement.automaticOrigin(visible: visible, size: size, busy: busy)
        let orb = CGRect(origin: point, size: size)
        #expect(point.y == OrbPlacement.origin(of: .topRight, in: visible, size: size).y)
        #expect(orb.minX >= 400 && orb.maxX <= 560)
        #expect(!busy.contains { $0.intersects(orb) })
    }

    @Test func prefersTheGapNearestTheTopRight() {
        // Two gaps: 200–300 on the left and 1000–1120 on the right.
        let busy = layout(leftEnd: 200, rightStart: 1120, extra: [CGRect(x: 300, y: 0, width: 700, height: 870)])
        let point = OrbPlacement.openSpot(visible: visible, size: size, busy: busy)
        #expect(point.map { $0.x >= 1000 && $0.x + 58 <= 1120 } == true)
    }

    @Test func fullTopEdgeHasNoOpenSpot() {
        let busy = OrbPlacement.busyZones(
            windows: [CGRect(x: 0, y: 0, width: 1440, height: 870)], isDesktop: false, visible: visible)
        #expect(OrbPlacement.openSpot(visible: visible, size: size, busy: busy) == nil)
    }

    @Test func noAnchorSitsAtTheBottom() {
        for anchor in OrbPlacement.Anchor.allCases {
            let point = OrbPlacement.origin(of: anchor, in: visible, size: size)
            #expect(point.y > visible.minY + OrbPlacement.margin)
        }
    }

    @Test func smallWindowOnTheLeftKeepsTopRightFree() {
        let window = CGRect(x: 100, y: 300, width: 600, height: 500)
        let busy = OrbPlacement.busyZones(windows: [window], isDesktop: false, visible: visible)
        let point = OrbPlacement.automaticOrigin(visible: visible, size: size, busy: busy)
        #expect(point == OrbPlacement.origin(of: .topRight, in: visible, size: size))
    }

    @Test func avoidsToolbarsOfEveryVisibleWindow() {
        // Browser on the left half, desktop icons exposed on the right.
        let browser = CGRect(x: 0, y: 0, width: 900, height: 870)
        let busy = OrbPlacement.busyZones(windows: [browser], isDesktop: true, visible: visible)
        let point = OrbPlacement.automaticOrigin(visible: visible, size: size, busy: busy)
        #expect(point == OrbPlacement.origin(of: .leftMiddle, in: visible, size: size))
    }

    @Test func desktopAvoidsIconColumnOnTheRight() {
        let busy = OrbPlacement.busyZones(windows: [], isDesktop: true, visible: visible)
        let point = OrbPlacement.automaticOrigin(visible: visible, size: size, busy: busy)
        #expect(point == OrbPlacement.origin(of: .topLeft, in: visible, size: size))
    }

    @Test func dropIsClampedOnScreenAndSnappedToEdges() {
        #expect(
            OrbPlacement.snapped(CGPoint(x: -200, y: 5000), visible: visible, size: size)
                == CGPoint(x: 14, y: 870 - 14 - 58))
        #expect(
            OrbPlacement.snapped(CGPoint(x: 1340, y: 400), visible: visible, size: size) == CGPoint(x: 1368, y: 400))
        #expect(OrbPlacement.snapped(CGPoint(x: 700, y: 400), visible: visible, size: size) == CGPoint(x: 700, y: 400))
    }

    @Test func relativePositionRoundTripsAcrossScreens() {
        let point = CGPoint(x: 700, y: 400)
        let relative = OrbPlacement.relative(point, visible: visible, size: size)
        #expect(OrbPlacement.absolute(relative, visible: visible, size: size) == point)

        let external = CGRect(x: 1440, y: -200, width: 2560, height: 1415)
        let moved = OrbPlacement.absolute(relative, visible: external, size: size)
        #expect(external.contains(CGRect(origin: moved, size: size)))
    }

    @Test func positionStoreSavesPerApp() {
        let store = OrbPositionStore(suite: "friday.tests.orb.\(UUID().uuidString)")
        store.save(CGPoint(x: 0.9, y: 0.1), for: "com.google.Chrome")
        #expect(store.position(for: "com.google.Chrome") == CGPoint(x: 0.9, y: 0.1))
        #expect(store.position(for: OrbPositionStore.desktopKey) == nil)
        store.reset("com.google.Chrome")
        #expect(store.position(for: "com.google.Chrome") == nil)
    }
}
