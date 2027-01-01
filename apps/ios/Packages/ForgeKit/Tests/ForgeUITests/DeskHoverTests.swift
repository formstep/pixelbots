#if os(macOS)
import AppKit
import SwiftUI
import Testing

@testable import ForgeUI

/// What's pressed or under the pointer, which no picture of a page shows.
@MainActor
@Suite(.serialized) struct DeskHovers {
    private nonisolated static let grounds: [(ground: Paint, ink: Paint)] = [
        (.accentFill, .onAccent), (.raised, .text), (.panel, .text),
    ]

    @Test(arguments: [ColorScheme.dark, .light], [false, true])
    func sidebarBlursBehindTheWindowUnlessTransparencyIsReduced(_ scheme: ColorScheme, _ solid: Bool) async throws {
        let side = DeskSide().frame(width: 180, height: 180)
            .environment(\.colorScheme, scheme)
            .environment(\._accessibilityReduceTransparency, solid)
        let host = NSHostingView(rootView: side)
        host.frame = CGRect(x: 0, y: 0, width: 180, height: 180)
        let window = NSWindow(contentRect: host.frame, styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = host
        defer { window.close() }
        host.layoutSubtreeIfNeeded()
        func hasFrost(_ view: NSView) -> Bool {
            if let effect = view as? NSVisualEffectView, effect.material == .sidebar,
               effect.blendingMode == .behindWindow, !effect.isHidden { return true }
            return view.subviews.contains { hasFrost($0) }
        }
        #expect(hasFrost(host) == !solid)
        let setting = Setting(name: "glass", scheme: scheme, screen: CGSize(width: 180, height: 180),
                              foot: 0, head: 0, isSolid: solid)
        let picture = try await Stage(side.background(Color.blue), of: Demo().session, setting).picture()
        let center = CGRect(x: 86, y: 86, width: 8, height: 8)
        if solid { #expect(picture.isOnly(.panel, in: center, scheme)) }
        try picture.keep("sidebar-\(scheme)-\(solid ? "solid" : "glass")")
    }

    /// White, black and gray all answer, and what's on them stays readable.
    /// Nothing beside a round button is veiled with it.
    @Test(arguments: [ColorScheme.dark, .light])
    func everyGroundAnswersAndStaysReadable(_ scheme: ColorScheme) async throws {
        let side: CGFloat = 40
        let discs = HStack(spacing: 0) {
            ForEach(Self.grounds.indices, id: \.self) { at in
                Circle().fill(Self.grounds[at].ground).frame(width: side, height: side)
                    .lighterWhenOver(Self.grounds[at].ink)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomLeading)
        .environment(\.isPressed, true)
        .environment(\.isDesk, true)
        let setting = Setting(
            name: "desk", screen: CGSize(width: side * 3, height: side * 3), foot: 0, head: 0
        ).with { $0.scheme = scheme }
        let drawn = try await Stage(discs, of: Demo().session, setting).picture()
        try drawn.keep("desk-pressed-\(scheme)")
        for (at, pair) in Self.grounds.enumerated() {
            let left = CGFloat(at) * side
            let lit = try #require(drawn.pixels(CGRect(x: left + side / 2, y: side * 2.5, width: 1, height: 1)).first)
            let (ground, ink) = scheme == .dark
                ? (pair.ground.values.dark, pair.ink.values.dark) : (pair.ground.values.light, pair.ink.values.light)
            #expect(contrast(lit, ground) > 1.1, "\(pair) doesn't answer")
            #expect(contrast(lit, ink) >= 4.5, "\(pair) can't be read: \(contrast(lit, ink))")
            #expect(drawn.isOnly(.canvas, in: CGRect(x: left, y: side * 2, width: 3, height: 3), scheme), "\(pair)")
        }
    }
}
#endif
