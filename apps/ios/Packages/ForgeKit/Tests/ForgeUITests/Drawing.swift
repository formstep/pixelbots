import Foundation
import ImageIO
import SwiftUI
import Testing
import UniformTypeIdentifiers

@testable import ForgeUI

/// A screen drawn on a Mac at a phone's size. A failed check says only that
/// it's one, not each pixel.
struct Drawn: CustomTestStringConvertible, CustomTestReflectable {
    var testDescription: String { "a picture" }
    var customTestMirror: Mirror { Mirror(self, children: EmptyCollection<Mirror.Child>()) }

    let image: CGImage
    /// `0xRRGGBB`, row by row from the top.
    let pixels: [UInt32]

    static let scale = 2

    init(_ image: CGImage) throws {
        var pixels = [UInt32](repeating: 0, count: image.width * image.height)
        let space = try #require(CGColorSpace(name: CGColorSpace.sRGB))
        let info =
            CGBitmapInfo.byteOrder32Little.rawValue | CGImageAlphaInfo.noneSkipFirst.rawValue
        try pixels.withUnsafeMutableBytes { bytes in
            let context = CGContext(
                data: bytes.baseAddress, width: image.width, height: image.height,
                bitsPerComponent: 8, bytesPerRow: image.width * 4, space: space, bitmapInfo: info)
            let whole = CGRect(x: 0, y: 0, width: image.width, height: image.height)
            try #require(context).draw(image, in: whole)
        }
        self.image = image
        self.pixels = pixels.map { $0 & 0xFFFFFF }
    }

    func pixels(_ area: CGRect) -> [UInt32] {
        let scale = CGFloat(Self.scale)
        let across = Int(area.minX * scale)..<Int(area.maxX * scale)
        return (Int(area.minY * scale)..<Int(area.maxY * scale)).flatMap { y in
            across.map { pixels[y * image.width + $0] }
        }
    }

    /// Whether a color is in the picture, near enough: a glyph's thin
    /// strokes mix with the ground.
    func has(_ paint: Paint, _ scheme: ColorScheme) -> Bool {
        let hex = scheme == .dark ? paint.values.dark : paint.values.light
        return pixels.contains { Self.isNear($0, hex) }
    }

    /// The same of an area.
    func has(_ paint: Paint, in area: CGRect, _ scheme: ColorScheme = .dark) -> Bool {
        let hex = scheme == .dark ? paint.values.dark : paint.values.light
        return pixels(area).contains { Self.isNear($0, hex) }
    }

    /// Whether an area is of one color and nothing shows in it.
    func isOnly(_ paint: Paint, in area: CGRect, _ scheme: ColorScheme = .dark) -> Bool {
        let hex = scheme == .dark ? paint.values.dark : paint.values.light
        return pixels(area).allSatisfy { Self.isNear($0, hex) }
    }

    /// Whether two pictures show the same in the same places.
    func looksLike(_ other: Drawn) -> Bool {
        pixels.elementsEqual(other.pixels, by: Self.isNear)
    }

    /// The same of an area.
    func looksLike(_ other: Drawn, in area: CGRect) -> Bool {
        pixels(area).elementsEqual(other.pixels(area), by: Self.isNear)
    }

    /// How high the prompt is, with its outline. It's read between the plus
    /// and the words, where only its ground is drawn.
    func promptHeight(_ scheme: ColorScheme) -> CGFloat {
        let column = 68 * Self.scale
        let hex = scheme == .dark ? Paint.field.values.dark : Paint.field.values.light
        let rows = (0..<image.height).count { Self.isNear(pixels[$0 * image.width + column], hex) }
        return CGFloat(rows) / CGFloat(Self.scale) + 2 * Space.hair
    }

    /// From the first to the last row a color is in, in points.
    func rows(of paint: Paint, _ scheme: ColorScheme) -> ClosedRange<CGFloat>? {
        let hex = scheme == .dark ? paint.values.dark : paint.values.light
        let isIn = { pixels[$0 * image.width..<($0 + 1) * image.width].contains { Self.isNear($0, hex) } }
        let rows = (0..<image.height).filter(isIn)
        guard let first = rows.first, let last = rows.last else { return nil }
        return CGFloat(first) / CGFloat(Self.scale)...CGFloat(last) / CGFloat(Self.scale)
    }

    /// Nothing of what's scrolled away stands beside the bar's title, and
    /// right under the bar it's nearly gone.
    @MainActor
    func expectFade(_ setting: Setting, _ name: String) {
        let bar = setting.head + Stage.bar - Stage.statusBar
        let wide = setting.screen.width - 2 * Space.margin
        // Under the back button and the title, which are the system's.
        let under = CGRect(x: Space.margin, y: bar - Space.xs, width: wide, height: Space.xs)
        #expect(isOnly(.canvas, in: under, setting.scheme), "\(name), \(setting.name)")
        let below = CGRect(x: Space.margin, y: bar, width: wide, height: Space.xs)
        #expect(!has(.text, in: below, setting.scheme), "\(name), \(setting.name)")
    }

    private static func isNear(_ a: UInt32, _ b: UInt32) -> Bool {
        [16, 8, 0].allSatisfy { shift in
            abs(Int(a >> shift & 0xFF) - Int(b >> shift & 0xFF)) <= 3
        }
    }

    /// `FORGE_SHOTS=<folder>` keeps the picture for looking.
    func keep(_ name: String) throws {
        guard let folder = ProcessInfo.processInfo.environment["FORGE_SHOTS"] else { return }
        try FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)
        let file = URL(filePath: folder).appending(path: "\(name).png") as CFURL
        let type = UTType.png.identifier as CFString
        let png = try #require(CGImageDestinationCreateWithURL(file, type, 1, nil))
        CGImageDestinationAddImage(png, image, nil)
        #expect(CGImageDestinationFinalize(png))
    }
}
