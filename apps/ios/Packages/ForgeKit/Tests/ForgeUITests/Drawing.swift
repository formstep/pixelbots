import AppKit
import ForgeText
import ImageIO
import SwiftUI
import Testing
import UniformTypeIdentifiers

@testable import ForgeStore
@testable import ForgeUI

/// A screen drawn on a Mac at a phone's size.
struct Drawn {
    let image: CGImage
    /// `0xRRGGBB`, row by row from the top.
    let pixels: [UInt32]

    static let scale = 2

    /// The color at a point of the screen.
    subscript(x: CGFloat, y: CGFloat) -> UInt32 {
        pixels[Int(y * CGFloat(Self.scale)) * image.width + Int(x * CGFloat(Self.scale))]
    }

    /// Whether a color is in the picture, near enough: a glyph's thin
    /// strokes mix with the ground.
    func has(_ paint: Paint, _ scheme: ColorScheme) -> Bool {
        let hex = scheme == .dark ? paint.values.dark : paint.values.light
        return pixels.contains { Self.isNear($0, hex) }
    }

    static func isNear(_ a: UInt32, _ b: UInt32) -> Bool {
        [16, 8, 0].allSatisfy { shift in
            abs(Int(a >> shift & 0xFF) - Int(b >> shift & 0xFF)) <= 3
        }
    }

    /// The rows of points, within `columns`, in which something is drawn on
    /// the canvas: from where to where, top to bottom.
    func bands(in columns: Range<CGFloat>, _ scheme: ColorScheme) -> [Range<CGFloat>] {
        let ground = scheme == .dark ? Paint.canvas.values.dark : Paint.canvas.values.light
        let scale = CGFloat(Self.scale)
        let across = Int(columns.lowerBound * scale)..<Int(columns.upperBound * scale)
        var bands: [Range<CGFloat>] = []
        var start: Int?
        for y in 0...image.height {
            let isInked =
                y < image.height
                && across.contains { !Self.isNear(pixels[y * image.width + $0], ground) }
            if isInked {
                start = start ?? y
            } else if let from = start {
                bands.append(CGFloat(from) / scale..<CGFloat(y) / scale)
                start = nil
            }
        }
        return bands
    }
}

/// How a screen is drawn.
struct Setting {
    var name: String
    var scheme = ColorScheme.dark
    var size = DynamicTypeSize.large
    /// The phone's, as the mockups are drawn: 402 by 874, or 393 by 852.
    var screen = CGSize(width: 402, height: 874)

    static let dark = Setting(name: "dark")
    static let light = Setting(name: "light", scheme: .light)
    static let largest = Setting(
        name: "ax3", size: .accessibility3, screen: CGSize(width: 393, height: 852))
    static let all = [dark, light, largest]
}

/// The system's parts around a screen, which a Mac doesn't have: the status
/// bar's room, the top bar's buttons and the home indicator's room. Only to
/// lay a picture beside the mockups.
private struct Phone<Screen: View>: View {
    let session: Session
    @ViewBuilder let screen: Screen

    static var top: CGFloat { 62 }
    static var bar: CGFloat { 52 }
    static var bottom: CGFloat { 34 }

    var body: some View {
        screen
            .safeAreaPadding(.bottom, Self.bottom)
            .safeAreaPadding(.top, Self.top + Self.bar)
            .overlay(alignment: .top) {
                HStack {
                    if let shown = session.shownFactory {
                        glass {
                            FactoryLabel(
                                name: shown.name, waitsElsewhere: session.waitsElsewhere)
                        }
                    }
                    Spacer()
                    if let count = session.shown?.waiting, count > 0 {
                        glass { WaitingLabel(count: count) }
                    }
                }
                .dynamicTypeSize(.large)
                .padding(.horizontal, Space.l)
                .padding(.top, Self.top)
            }
    }

    private func glass(@ViewBuilder _ label: () -> some View) -> some View {
        label()
            .padding(.horizontal, 14)
            .frame(height: Space.tap)
            .background(Paint.raised, in: .capsule)
    }
}

/// As sharp as a picture is kept, whatever screen the Mac has.
private final class SharpWindow: NSWindow {
    override var backingScaleFactor: CGFloat { CGFloat(Drawn.scale) }
}

@MainActor
func draw(
    _ screen: some View, of session: Session, _ look: Setting, _ whereabouts: Whereabouts,
    after wait: Duration = .milliseconds(60)
) async throws -> Drawn {
    let page = Phone(session: session) { screen }
        .frame(width: look.screen.width, height: look.screen.height)
        .background(Paint.canvas)
        .ignoresSafeArea()
        .monospacedDigit()
        .tint(Paint.text)
        .environment(whereabouts)
        .environment(\.colorScheme, look.scheme)
        .environment(\.dynamicTypeSize, look.size)
    let host = NSHostingView(rootView: page)
    host.frame = CGRect(origin: .zero, size: look.screen)
    // It's never put on the Mac's own screen.
    let window = SharpWindow(
        contentRect: host.frame, styleMask: .borderless, backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.appearance = NSAppearance(named: look.scheme == .dark ? .darkAqua : .aqua)
    window.contentView = host
    defer { window.close() }
    host.layoutSubtreeIfNeeded()
    // What's measured on the screen is laid out once more.
    try await Task.sleep(for: wait)
    host.layoutSubtreeIfNeeded()
    let (wide, high) = (Int(look.screen.width), Int(look.screen.height))
    let made = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: wide * Drawn.scale, pixelsHigh: high * Drawn.scale,
        bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
        colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)
    let bitmap = try #require(made?.retagging(with: .sRGB))
    bitmap.size = look.screen
    host.cacheDisplay(in: host.bounds, to: bitmap)
    return try read(#require(bitmap.cgImage))
}

private func read(_ image: CGImage) throws -> Drawn {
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
    return Drawn(image: image, pixels: pixels.map { $0 & 0xFFFFFF })
}

/// `FORGE_SHOTS=<folder>` keeps the pictures for looking.
func keep(_ drawn: Drawn, _ name: String) throws {
    guard let folder = ProcessInfo.processInfo.environment["FORGE_SHOTS"] else { return }
    try FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)
    let file = URL(filePath: folder).appending(path: "\(name).png") as CFURL
    let type = UTType.png.identifier as CFString
    let png = try #require(CGImageDestinationCreateWithURL(file, type, 1, nil))
    CGImageDestinationAddImage(png, drawn.image, nil)
    #expect(CGImageDestinationFinalize(png))
}
