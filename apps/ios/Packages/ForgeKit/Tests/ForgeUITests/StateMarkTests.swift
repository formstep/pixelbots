import ForgeDemo
import ForgeWire
import Metal
import QuartzCore
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI

/// The marks of a state that the app draws itself (apps/ios/DESIGN.md, Icons).
@Suite struct StateMarks {
    private static let marks: [(standing: Standing, mark: PixelMark)] = [
        (.working, .tiles), (.failed, .crack), (.asksYou, .dot), (.reached, .warning),
    ]

    // MARK: Their shapes

    @Test func attentionIsASmallBluePixelDot() throws {
        let dot = try #require(Symbol.waits.pixels)
        #expect(dot.wide == 9 && dot.high == 9)
        let widths = (0..<dot.high).map { row in dot.boxes().count { $0.y == row } }
        #expect(widths == [3, 7, 7, 9, 9, 9, 7, 7, 3])
        let blue = Paint(markOf: .asksYou).values
        for color in [blue.dark, blue.light] {
            #expect(color & 255 > (color >> 8) & 255)
            #expect((color >> 8) & 255 > color >> 16)
        }
    }

    @Test func eachIsMadeOfWholePixelsInItsRoom() {
        for mark in PixelMark.allCases {
            let cells = mark.boxes().flatMap { box in
                (0..<box.wide).flatMap { x in (0..<box.high).map { y in [box.x + x, box.y + y] } }
            }
            #expect(Set(cells).count == cells.count, "\(mark) draws a pixel twice")
            #expect(mark.wide <= PixelMark.across && mark.boxes().map(\.x).min() == 0, "\(mark)")
            #expect(mark.boxes().map(\.y).min() == 0, "\(mark)")
        }
        #expect(PixelMark.allCases.map(\.wide).max() == PixelMark.across)
    }

    /// From one step to the next one tile moves by one pixel, none touches
    /// another, and the last step leads to the first.
    @Test func oneTileSlidesAtATime() {
        for step in 0..<PixelMark.steps {
            let tiles = PixelMark.tiles.boxes(at: step)
            let next = PixelMark.tiles.boxes(at: (step + 1) % PixelMark.steps)
            #expect(tiles.count == 5 && tiles.allSatisfy { $0.wide == 3 && $0.high == 3 })
            #expect(tiles.allSatisfy { $0.x >= 0 && $0.y >= 0 && $0.x <= 8 && $0.y <= 4 }, "\(step)")
            let gone = Set(tiles).subtracting(next)
            let come = Set(next).subtracting(tiles)
            #expect(gone.count == 1 && come.count == 1, "\(step)")
            if let from = gone.first, let to = come.first {
                #expect(abs(from.x - to.x) + abs(from.y - to.y) == 1, "\(step)")
            }
            for (at, one) in tiles.enumerated() {
                for other in tiles[(at + 1)...] {
                    #expect(abs(one.x - other.x) > 3 || abs(one.y - other.y) > 3, "\(step)")
                }
            }
        }
    }

    // MARK: How they move

    /// What the system shows at each step's middle, on both kinds of screens:
    /// the tiles where the step has them, and nothing between two pixels.
    @MainActor @Test(arguments: [1, 2]) func theSystemMovesThemStepByStep(_ scale: Int) throws {
        let tiles = TilesLayer()
        let green = Paint.good.color(.dark).resolve(in: EnvironmentValues()).cgColor
        tiles.show(pixel: 1, scale: CGFloat(scale), color: green)
        let moves = try #require(tiles.animation(forKey: "moves") as? CAKeyframeAnimation)
        #expect(moves.calculationMode == .discrete && moves.repeatCount == .infinity)
        let film = try Film(tiles, size: CGSize(width: 13, height: 9), scale: scale)
        var at = moves.beginTime + 5 * moves.duration
        for (step, time) in Motion.tiles {
            let drawn = try film.picture(at: at + time / 2)
            #expect(drawn.finds(.tiles, at: step, in: .good, .dark, scale: scale) == 1, "\(step)")
            at += time
        }
    }

    /// On the Mac's pages the moving tiles stand to the pixel where they rest
    /// with Reduce Motion: in the sidebar, on a card, in a chat's line.
    // Two working bots in the sidebar, plus each active work row.
    @MainActor @Test(arguments: [("board:shop", 4), ("bot:backend-developer", 3)])
    func theyMoveWhereTheyRest(_ place: String, _ count: Int) async throws {
        var setting = Self.window
        setting.isStill = false
        setting.held = [.awake: .still, .working: .still]
        var pictures: [Drawn] = []
        for isInFront in [true, false] {
            let stage = try await desk(place, setting, isInFront: isInFront)
            _ = try stage.picture()
            #expect((stage.movingTiles > 0) == isInFront && !stage.tilesTakeClicks)
            try pictures.append(stage.picture())
            try pictures.last?.keep("tiles-\(place.prefix(3))-\(isInFront)")
        }
        let found = pictures.map { $0.finds(.tiles, in: .good, .dark, scale: Drawn.scale) }
        #expect(found == [count, count])
    }

    /// The others on real pages: each as often as it's said there, and none
    /// between two pixels. Both projects that need you have a dot beside their time.
    /// Run 145 opens card #84, with a failure mark in the status chip
    /// and another beside the failed update.
    /// Waiting opens the chat's one question, not its old marked heading.
    @MainActor @Test(arguments: [
        ("board:shop", PixelMark.crack, 1), ("board:shop", .dot, 8), ("run:145", .crack, 2), ("waiting", .dot, 6),
    ])
    func allAreSharpOnTheirPages(_ place: String, _ mark: PixelMark, _ count: Int) async throws {
        let stage = try await desk(place, Self.window, isInFront: true)
        _ = try stage.picture()
        let paint = mark == .crack ? Paint.failed : .attention
        let picture = try stage.picture()
        if place == "run:145" { try picture.keep("desk-run-145") }
        let found = picture.finds(mark, in: paint, .dark, scale: Drawn.scale)
        #expect(found == count)
    }

    /// One that comes later is where the others are.
    @MainActor @Test func allMoveTogether() async throws {
        let begins = { @MainActor () throws -> (Double, Double) in
            let tiles = TilesLayer()
            tiles.show(pixel: 1, scale: 1, color: .white)
            let moves = try #require(tiles.animation(forKey: "moves"))
            return (moves.beginTime, moves.duration)
        }
        let (first, round) = try begins()
        try await Task.sleep(for: .milliseconds(130))
        let rounds = try (begins().0 - first) / round
        #expect(abs(rounds - rounds.rounded()) < 0.001)
    }

    /// Where only the tiles are seen, VoiceOver says the word.
    @MainActor @Test func whatOnlyMovesIsHeard() async throws {
        let heard = try await desk("board:shop", Self.window, isInFront: true).heard()
        for name in ["developer", "Semicolons, not commas"] {
            let its = heard.filter { $0.label.contains(name) && $0.label.contains("working") }
            #expect(!its.isEmpty, "\(name): \(heard.map(\.label).filter { $0.contains(name) })")
        }
    }

    private static let window = Setting(
        name: "desk", screen: CGSize(width: 1_180, height: 780), foot: 0, head: 0)

    @MainActor
    private func desk(_ place: String, _ setting: Setting, isInFront: Bool) async throws -> Stage {
        let session = Session(link: DemoLink(hasPast: true), clock: .demo())
        let page = DeskView(session: session, opening: place).environment(\.appearsActive, isInFront)
        let stage = try await Stage(page, of: session, setting)
        try await until { session.shown?.bots.value != nil && session.shown?.asks.value != nil }
        // What's pushed comes half a second after its first place.
        try await Task.sleep(for: .milliseconds(700))
        try await stage.settle()
        return stage
    }

    // MARK: How they're drawn

    /// On a screen with one pixel a point and with two, on a page, a card and
    /// a chosen row, alone, after words and before them: every pixel of a mark
    /// is its color whole or the ground.
    @MainActor @Test(arguments: [1, 2], [ColorScheme.dark, .light])
    func eachIsSharp(_ scale: Int, _ scheme: ColorScheme) throws {
        for (standing, mark) in Self.marks {
            for (ground, isChosen) in [(Paint.canvas, false), (.panel, false), (.canvas, true)] {
                for isDesk in [true, false] {
                    // As beside a name, at a place that isn't a whole point.
                    let row = VStack(alignment: .leading, spacing: Space.s) {
                        HStack(spacing: Space.s) {
                            Text(verbatim: "qa").type(.callout)
                            StateMark(standing: standing)
                        }
                        SecondLineView(line: SecondLine(.words("developer"), .status(standing)))
                        ForgeLine(standing: standing, words: "since 10:44").fixedSize()
                    }
                    .environment(\._accessibilityReduceMotion, true)
                    let drawn = try draw(row, on: ground, isChosen, scheme, scale, isDesk: isDesk)
                    let found = drawn.finds(mark, in: Paint(markOf: standing), scheme, scale: scale)
                    #expect(found == 3, "\(mark) on \(ground), \(isChosen), \(isDesk)")
                }
            }
        }
    }

    /// Before what went wrong or warns, and in a row's lead, where a mark is
    /// no part of a line.
    @MainActor @Test(arguments: [1, 2], [ColorScheme.dark, .light])
    func aloneTheyAreSharpToo(_ scale: Int, _ scheme: ColorScheme) throws {
        for isDesk in [true, false] {
            let marks = VStack(alignment: .leading, spacing: Space.s) {
                FailureLine(words: "It failed.").fixedSize()
                WarningLine(words: "It warns.").fixedSize()
                LeadSymbol(symbol: .waits, paint: .attention)
                LeadSymbol(symbol: .failed, paint: .failed)
            }
            let drawn = try draw(marks, on: .panel, false, scheme, scale, isDesk: isDesk)
            // In a lead a mark's pixel is two points.
            let found = [scale, 2 * scale].map { drawn.finds(.crack, in: .failed, scheme, scale: $0) }
            #expect(found == (isDesk ? [1, 1] : [0, 2]), "\(isDesk)")
            #expect(drawn.finds(.warning, in: .bad, scheme, scale: scale) == 1, "\(isDesk)")
            #expect(drawn.finds(.dot, in: .attention, scheme, scale: 2 * scale) == 1, "\(isDesk)")
        }
    }

    /// The tiles move for what's worked on, and stand still with Reduce
    /// Motion, while the Mac is away and behind another window. No other
    /// mark ever moves.
    @MainActor @Test func theTilesMoveOnlyWhileYouLook() throws {
        for isAlone in [true, false] {
            #expect(try steps(isAlone) == [Self.step])
            #expect(try steps(isAlone, isStill: true) == [0])
            #expect(try steps(isAlone, isAway: true) == [0])
            #expect(try steps(isAlone, isInFront: false) == [0])
        }
        for (standing, mark) in Self.marks where standing != .working {
            let drawn = try draw(held(StateMark(standing: standing)), on: .canvas, false, .dark, 2)
            #expect(drawn.finds(mark, in: Paint(markOf: standing), .dark, scale: 2) == 1, "\(mark)")
        }
    }

    private static let step = 14

    /// Which of the two steps the tiles are at: where they rest, or the one
    /// they're held at.
    @MainActor
    private func steps(
        _ isAlone: Bool, isStill: Bool = false, isAway: Bool = false, isInFront: Bool = true
    ) throws -> [Int] {
        let line = SecondLine(.words("developer"), .status(.working))
        let view = Group {
            if isAlone { StateMark(standing: .working) } else { SecondLineView(line: line) }
        }
        let drawn = try draw(
            held(view, isStill: isStill, isAway: isAway, isInFront: isInFront), on: .canvas, false, .dark, 2)
        return [0, Self.step].filter { drawn.finds(.tiles, at: $0, in: .good, .dark, scale: 2) == 1 }
    }

    private func held(
        _ view: some View, isStill: Bool = false, isAway: Bool = false, isInFront: Bool = true
    ) -> some View {
        view.environment(\.heldStep, Self.step).environment(\.isMacAway, isAway)
            .environment(\.appearsActive, isInFront).environment(\._accessibilityReduceMotion, isStill)
    }

    /// A line isn't higher for a mark in it, so rows with and without one are
    /// as high.
    @MainActor @Test func aMarkMakesNoLineHigher() throws {
        for standing in Self.marks.map(\.standing) + [.done] {
            let host = NSHostingView(rootView: StateMark(standing: standing).environment(\.isDesk, true))
            #expect(host.fittingSize.height == Measures.desk(isBold: false).footnote.line, "\(standing.word)")
        }
    }

    /// All of them at once, for looking.
    @MainActor @Test(arguments: [1, 2], [ColorScheme.dark, .light])
    func theMarksForLooking(_ scale: Int, _ scheme: ColorScheme) throws {
        let all = [Standing.working, .asksYou, .failed, .reached, .of(.known(.queued)), .of(.known(.comingIn))]
        let sheet = VStack(alignment: .leading, spacing: Space.m) {
            ForEach(all, id: \.word) { standing in
                HStack(spacing: Space.l) {
                    StateMark(standing: standing)
                    SecondLineView(line: SecondLine(.words("qa"), .status(standing), .words("5 min")))
                    FailureLine(words: standing.word).fixedSize()
                    WarningLine(words: standing.word)
                }
            }
        }
        try draw(sheet, on: .canvas, false, scheme, scale)
            .keep("marks-\(scheme == .dark ? "dark" : "light")-\(scale)x")
    }

    @MainActor
    private func draw(
        _ view: some View, on ground: Paint, _ isChosen: Bool, _ scheme: ColorScheme, _ scale: Int,
        isDesk: Bool = true
    ) throws -> Drawn {
        let renderer = ImageRenderer(
            content: view.padding(Space.m)
                .background(Paint.text.opacity(isChosen ? Desk.chosen : 0)).background(ground)
                .environment(\.isDesk, isDesk)
                .environment(\.colorScheme, scheme).environment(\.dynamicTypeSize, .large))
        renderer.scale = CGFloat(scale)
        return try Drawn(#require(renderer.cgImage))
    }
}

extension Drawn {
    /// How often a mark stands in the picture with every pixel as it should
    /// be: its ink whole, and between it one color, the ground's.
    func finds(
        _ mark: PixelMark, at step: Int = 0, in paint: Paint, _ scheme: ColorScheme, scale: Int
    ) -> Int {
        let ink = hex(of: paint, scheme)
        let (wide, high) = (mark.wide * scale, mark.high * scale)
        var isInk = [Bool](repeating: false, count: wide * high)
        for box in mark.boxes(at: step) {
            for y in box.y * scale..<(box.y + box.high) * scale {
                for x in box.x * scale..<(box.x + box.wide) * scale { isInk[y * wide + x] = true }
            }
        }
        guard image.width > wide, image.height > high else { return 0 }
        var found = 0
        for top in 0..<(image.height - high) {
            for left in 0..<(image.width - wide) {
                var ground: UInt32?
                let fits = isInk.indices.allSatisfy { at in
                    let pixel = pixels[(top + at / wide) * image.width + left + at % wide]
                    if isInk[at] { return Self.isNear(pixel, ink) }
                    if ground == nil { ground = pixel }
                    return ground.map { Self.isNear(pixel, $0) } ?? false && !Self.isNear(pixel, ink)
                }
                if fits { found += 1 }
            }
        }
        return found
    }
}

/// What the window server would show of a layer at a time.
@MainActor private struct Film {
    private let renderer: CARenderer
    private let texture: any MTLTexture
    private let queue: any MTLCommandQueue

    init(_ layer: CALayer, size: CGSize, scale: Int) throws {
        let device = try #require(MTLCreateSystemDefaultDevice())
        let its = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .bgra8Unorm, width: Int(size.width) * scale, height: Int(size.height) * scale,
            mipmapped: false)
        its.usage = [.renderTarget, .shaderRead]
        its.storageMode = .shared
        texture = try #require(device.makeTexture(descriptor: its))
        queue = try #require(device.makeCommandQueue())
        let ground = CALayer()
        ground.frame = CGRect(x: 0, y: 0, width: its.width, height: its.height)
        ground.backgroundColor = .black
        let page = CALayer()
        page.anchorPoint = .zero
        page.bounds = CGRect(origin: .zero, size: size)
        page.transform = CATransform3DMakeScale(CGFloat(scale), CGFloat(scale), 1)
        layer.position = CGPoint(x: 1, y: 1)
        page.addSublayer(layer)
        ground.addSublayer(page)
        renderer = CARenderer(
            mtlTexture: texture,
            options: [kCARendererColorSpace: CGColorSpace(name: CGColorSpace.sRGB) as Any, kCARendererMetalCommandQueue: queue])
        renderer.layer = ground
        renderer.bounds = ground.bounds
        CATransaction.flush()
    }

    func picture(at time: CFTimeInterval) throws -> Drawn {
        renderer.beginFrame(atTime: time, timeStamp: nil)
        renderer.addUpdate(renderer.bounds)
        renderer.render()
        renderer.endFrame()
        let last = try #require(queue.makeCommandBuffer())
        last.commit()
        last.waitUntilCompleted()
        let (wide, high) = (texture.width, texture.height)
        var bytes = [UInt8](repeating: 0, count: wide * high * 4)
        texture.getBytes(&bytes, bytesPerRow: wide * 4, from: MTLRegionMake2D(0, 0, wide, high), mipmapLevel: 0)
        let provider = try #require(CGDataProvider(data: Data(bytes) as CFData))
        let info = CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)
        let image = CGImage(
            width: wide, height: high, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: wide * 4,
            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: info, provider: provider, decode: nil,
            shouldInterpolate: false, intent: .defaultIntent)
        return try Drawn(#require(image))
    }
}
