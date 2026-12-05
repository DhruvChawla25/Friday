// Friday — local-first macOS assistant
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

import AppKit
import SwiftUI

/// The orb's ribbon, drawn once. Its look depends only on the rotation, so
/// the frames loop forever. The orbit rings' wobble repeats every two
/// turns, so the loop covers two turns.
enum RibbonFrames {
    static let turns = 2
    /// Two 9 s turns at 20 fps.
    static let count = 360

    @MainActor
    static func render(segments: Int, side: CGFloat, scale: CGFloat, count: Int = count) -> [CGImage] {
        (0..<count).compactMap { index in
            let yaw = Double(index) / Double(count) * Double(turns) * 2 * .pi
            let renderer = ImageRenderer(
                content: Canvas { context, size in
                    RibbonPainter.draw(
                        in: &context, size: size, yaw: yaw, time: 0, segments: segments, showsOrbits: true,
                        showsStars: false)
                }
                .frame(width: side, height: side))
            renderer.scale = scale
            return renderer.cgImage
        }
    }

    /// Which of the `count` frames to show, evenly spaced, so the loop of
    /// `duration` seconds plays at about `frameRate` frames per second.
    static func indices(count: Int, duration: Double, frameRate: Double) -> [Int] {
        let shown = max(1, min(count, Int((duration * frameRate).rounded())))
        return (0..<shown).map { $0 * count / shown }
    }
}

/// The orb's ribbon as a looping Core Animation flip-book. Core Animation
/// plays it in the system's render server, so Friday itself does no
/// drawing at all while the orb spins.
struct PrerenderedRibbonView: NSViewRepresentable {
    var segments = 48
    var period: Double = 9
    var frameRate: Double = OrbAnimation.idleFrameRate
    var paused = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func makeNSView(context: Context) -> RibbonLayerView {
        RibbonLayerView(segments: segments)
    }

    func updateNSView(_ view: RibbonLayerView, context: Context) {
        view.configure(period: period, frameRate: frameRate, playing: !paused && !reduceMotion)
    }
}

final class RibbonLayerView: NSView {
    private let segments: Int
    private var frames: [CGImage] = []
    private var renderedFor: (side: CGFloat, scale: CGFloat)?
    private var period: Double = 9
    private var frameRate: Double = OrbAnimation.idleFrameRate
    private var playing = true
    private static let animationKey = "ribbon"

    init(segments: Int) {
        self.segments = segments
        super.init(frame: .zero)
        wantsLayer = true
        layer?.contentsGravity = .resizeAspect
        setAccessibilityElement(false)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not supported") }

    func configure(period: Double, frameRate: Double, playing: Bool) {
        guard period != self.period || frameRate != self.frameRate || playing != self.playing else { return }
        self.period = period
        self.frameRate = frameRate
        self.playing = playing
        restartAnimation()
    }

    override func layout() {
        super.layout()
        renderIfNeeded()
    }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        renderIfNeeded()
    }

    private func renderIfNeeded() {
        let side = min(bounds.width, bounds.height)
        let scale = window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 2
        guard side > 0, renderedFor?.side != side || renderedFor?.scale != scale else { return }
        renderedFor = (side, scale)
        layer?.contentsScale = scale
        frames = RibbonFrames.render(segments: segments, side: side, scale: scale)
        restartAnimation()
    }

    private func restartAnimation() {
        guard let layer, !frames.isEmpty else { return }
        layer.removeAnimation(forKey: Self.animationKey)
        // Paused (hidden, screen off or Reduce Motion): hold one still frame.
        layer.contents = frames[0]
        guard playing else { return }
        let animation = CAKeyframeAnimation(keyPath: "contents")
        let duration = period * Double(RibbonFrames.turns)
        animation.values = RibbonFrames.indices(count: frames.count, duration: duration, frameRate: frameRate)
            .map { frames[$0] }
        animation.calculationMode = .discrete
        animation.duration = duration
        animation.repeatCount = .infinity
        animation.isRemovedOnCompletion = false
        layer.add(animation, forKey: Self.animationKey)
    }
}
