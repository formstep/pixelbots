import Foundation
import ImageIO
import SwiftUI
import Testing
import UniformTypeIdentifiers

@testable import ForgeText
@testable import ForgeUI

/// A screen drawn on a Mac at a phone's size. A failed check says only that
/// it's one, not each pixel.
struct Drawn: CustomTestStringConvertible, CustomTestReflectable {
    var testDescription: String { "a picture" }
    var customTestMirror: Mirror { Mirror(self, children: EmptyCollection<Mirror.Child>()) }

    let image: CGImage
    /// `0xRRGGBB`, row by row from the top.
    let pixels: [UInt32]

    /// Pixels a point. `FORGE_SCALE=1` draws as a Mac's screen that isn't
    /// Retina does, where a face's pixel is a whole point.
    static let scale = Int(ProcessInfo.processInfo.environment["FORGE_SCALE"] ?? "") ?? 2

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

    /// The value a role has in this picture.
    func hex(of paint: Paint, _ scheme: ColorScheme) -> UInt32 {
        scheme == .dark ? paint.values.dark : paint.values.light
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
        let hex = hex(of: paint, scheme)
        return pixels.contains { Self.isNear($0, hex) }
    }

    /// Whether a bot's face of that hue is in the picture.
    func hasFace(_ hue: Hue) -> Bool {
        let body = CreatureTones(hue).body
        return pixels.contains { Self.isNear($0, body) }
    }

    func hasFace(_ hue: Hue, in area: CGRect) -> Bool {
        let body = CreatureTones(hue).body
        return pixels(area).contains { Self.isNear($0, body) }
    }

    /// Whether a mark is filled with it: 6 points wide and 3 high of nothing
    /// else. The accent is a near black or white, which the edges of letters
    /// go through too.
    func hasMark(_ paint: Paint, _ scheme: ColorScheme) -> Bool {
        let hex = hex(of: paint, scheme)
        let (wide, high) = (6 * Self.scale, 3 * Self.scale)
        // How many rows of it end at each column.
        var deep = [Int](repeating: 0, count: image.width)
        for row in 0..<image.height {
            var run = 0
            for (column, pixel) in pixels[row * image.width..<(row + 1) * image.width].enumerated() {
                deep[column] = Self.isNear(pixel, hex) ? deep[column] + 1 : 0
                run = deep[column] >= high ? run + 1 : 0
                if run >= wide { return true }
            }
        }
        return false
    }

    /// The same of an area.
    func has(_ paint: Paint, in area: CGRect, _ scheme: ColorScheme = .dark) -> Bool {
        let hex = hex(of: paint, scheme)
        return pixels(area).contains { Self.isNear($0, hex) }
    }

    /// Whether an area is of one color and nothing shows in it.
    func isOnly(_ paint: Paint, in area: CGRect, _ scheme: ColorScheme = .dark) -> Bool {
        let hex = hex(of: paint, scheme)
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

    /// How high the prompt is, with its outline; 0 where there's none.
    func promptHeight(_ scheme: ColorScheme) -> CGFloat {
        guard let rows = promptRows(scheme) else { return 0 }
        return CGFloat(rows.count) / CGFloat(Self.scale)
    }

    /// Its rows, by its outline: the two lowest hairlines that go straight
    /// from side to side, with its ground inside them. Its fill is nearly the
    /// canvas, which says nothing, and what scrolls passes outside them.
    func promptRows(_ scheme: ColorScheme) -> ClosedRange<Int>? {
        let grounds = [Paint.canvas, .field, .panel].map { hex(of: $0, scheme) }
        let side = 68 * Self.scale
        let across = { (row: Int) in
            pixels[row * image.width + side..<(row + 1) * image.width - side]
        }
        let isGround = { (row: Int) in
            guard (0..<image.height).contains(row) else { return false }
            return across(row).allSatisfy { pixel in grounds.contains { Self.isNear($0, pixel) } }
        }
        // The ground is `inside` it, that many rows down or up. As far out
        // it has ended: the edge of something that's filled is no hairline.
        let isLine = { (row: Int, inside: Int) in
            guard let first = across(row).first,
                !grounds.contains(where: { Self.isNear($0, first) }),
                across(row).allSatisfy({ Self.isNear($0, first) }),
                (0..<image.height).contains(row - inside),
                !across(row - inside).allSatisfy({ Self.isNear($0, first) })
            else { return false }
            return isGround(row + inside)
        }
        let rows = (0..<image.height).reversed()
        guard let foot = rows.first(where: { isLine($0, -2 * Self.scale) }),
            let top = rows.first(where: { $0 < foot - side / 2 && isLine($0, 2 * Self.scale) })
        else { return nil }
        return top...foot
    }

    /// From the first to the last row a color is in, in points.
    func rows(of paint: Paint, _ scheme: ColorScheme) -> ClosedRange<CGFloat>? {
        let hex = hex(of: paint, scheme)
        let isIn = { pixels[$0 * image.width..<($0 + 1) * image.width].contains { Self.isNear($0, hex) } }
        let rows = (0..<image.height).filter(isIn)
        guard let first = rows.first, let last = rows.last else { return nil }
        return CGFloat(first) / CGFloat(Self.scale)...CGFloat(last) / CGFloat(Self.scale)
    }

    /// What's scrolled away passes behind the bar and stays to be seen: no
    /// cover stands over it beside the bar's button, nor right under the bar.
    @MainActor
    func expectBehindBar(_ setting: Setting, _ name: String) {
        let bar = setting.head + Stage.bar - Stage.statusBar
        // A line and the gap over it, so that some of one is in it.
        let high = Measures(setting.size).line + Space.s
        let from = Space.margin + Space.tap + Space.l
        let beside = CGRect(
            x: from, y: bar - high, width: setting.screen.width - from - Space.margin, height: high)
        #expect(!isOnly(.canvas, in: beside, setting.scheme), "\(name), \(setting.name)")
        let below = CGRect(
            x: Space.margin, y: bar, width: setting.screen.width - 2 * Space.margin, height: high)
        #expect(!isOnly(.canvas, in: below, setting.scheme), "\(name), \(setting.name)")
    }

    static func isNear(_ a: UInt32, _ b: UInt32) -> Bool {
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
