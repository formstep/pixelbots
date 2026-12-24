import ForgeText
import Foundation
import ImageIO
import SwiftUI
import Testing
import UniformTypeIdentifiers

@testable import ForgeStore
@testable import ForgeUI

/// The lists drawn on a Mac. What they look like isn't compared: a Mac sets
/// type otherwise than a phone, and the bars aren't in them (docs/spec-ios.md
/// §12.1). `FORGE_SHOTS=<folder>` keeps them for looking.
@MainActor
@Suite struct Pictures {
    private static let width = 393

    private struct Drawn {
        let image: CGImage
        /// Each color in it, and how many of its pixels have it.
        let colors: [UInt32: Int]
        var height: Int { image.height }
    }

    private func draw(
        _ list: some View, _ scheme: ColorScheme, _ size: DynamicTypeSize, scale: CGFloat = 1
    ) throws -> Drawn {
        let page =
            list
            .frame(width: CGFloat(Self.width))
            .background(Paint.canvas)
            .monospacedDigit()
            .environment(\.colorScheme, scheme)
            .environment(\.dynamicTypeSize, size)
        let renderer = ImageRenderer(content: page)
        renderer.scale = scale
        let image = try #require(renderer.cgImage)
        var pixels = [UInt32](repeating: 0, count: image.width * image.height)
        let space = try #require(CGColorSpace(name: CGColorSpace.sRGB))
        let info = CGBitmapInfo.byteOrder32Little.rawValue | CGImageAlphaInfo.noneSkipFirst.rawValue
        try pixels.withUnsafeMutableBytes { bytes in
            let context = CGContext(
                data: bytes.baseAddress, width: image.width, height: image.height,
                bitsPerComponent: 8, bytesPerRow: image.width * 4, space: space, bitmapInfo: info)
            let whole = CGRect(x: 0, y: 0, width: image.width, height: image.height)
            try #require(context).draw(image, in: whole)
        }
        let colors = pixels.reduce(into: [:]) { $0[$1 & 0xFFFFFF, default: 0] += 1 }
        return Drawn(image: image, colors: colors)
    }

    private func keep(_ drawn: Drawn, _ name: String) throws {
        guard let folder = ProcessInfo.processInfo.environment["FORGE_SHOTS"] else { return }
        try FileManager.default.createDirectory(
            atPath: folder, withIntermediateDirectories: true)
        let file = URL(filePath: folder).appending(path: "\(name).png") as CFURL
        let type = UTType.png.identifier as CFString
        let png = try #require(CGImageDestinationCreateWithURL(file, type, 1, nil))
        CGImageDestinationAddImage(png, drawn.image, nil)
        #expect(CGImageDestinationFinalize(png))
    }

    /// Whether a color is in the picture, near enough: a glyph's thin
    /// strokes mix with the ground.
    private func has(_ paint: Paint, _ drawn: Drawn, _ scheme: ColorScheme) -> Bool {
        let hex = scheme == .dark ? paint.values.dark : paint.values.light
        return drawn.colors.keys.contains { color in
            [16, 8, 0].allSatisfy { shift in
                abs(Int(color >> shift & 0xFF) - Int(hex >> shift & 0xFF)) <= 3
            }
        }
    }

    @Test func eachListIsDrawnInItsColorsAndGrowsWithTheText() async throws {
        let demo = try await Demo()
        let (session, store) = (demo.session, demo.store)
        let moment = Moment(session.clock.now(), calendar: session.clock.calendar)
        let bots = BotsScreen(session: session, store: store).page.list(at: moment)
        let board = BoardScreen(session: session, store: store).page.list(at: moment)
        let factory = FactoryScreen(session: session, store: store).page.list(at: moment)
        let lists: [(String, AnyView, [Paint])] = [
            ("bots", AnyView(bots), [.text, .muted, .accent, .good, .botLime, .botRose]),
            ("board", AnyView(board), [.text, .muted, .accent, .botLime]),
            ("factory", AnyView(factory), [.text, .muted, .accent, .good, .bad, .botRose]),
        ]
        for (name, list, paints) in lists {
            var heights: [Int] = []
            for (look, scheme, size) in [
                ("dark", ColorScheme.dark, DynamicTypeSize.large), ("light", .light, .large),
                ("ax3", .dark, .accessibility3),
            ] {
                let drawn = try draw(list, scheme, size, scale: 3)
                let missing = (paints + [.canvas]).filter { !has($0, drawn, scheme) }
                #expect(missing == [], "\(name), \(look)")
                heights.append(drawn.height)
                try keep(drawn, "\(name)-\(look)")
            }
            #expect(heights[0] == heights[1])
            #expect(heights[2] > heights[0], "\(name) stacks at the large sizes")
        }
    }

    /// The avatar's three cells keep their width whatever the bot does, so
    /// names line up.
    @Test func theLeadIsAsWideWhateverTheBotDoes() throws {
        let look = Sparks(bots: ["developer"])["developer"]
        for size in [DynamicTypeSize.large, .accessibility5] {
            for status in ["idle", "queued", "running", "interrupted", "dreaming"] {
                let view = AvatarView(avatar: Avatar(look, .init(status)))
                    .environment(\.dynamicTypeSize, size)
                let image = try #require(ImageRenderer(content: view).cgImage)
                #expect(image.width == Int(Measures(size).lead), "\(status)")
                #expect(image.height == Int(Measures(size).line), "\(status)")
            }
        }
    }
}
