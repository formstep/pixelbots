import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI

/// All twelve shapes and hues, and when a face looks left and right
/// (apps/ios/DESIGN.md, Faces).
@MainActor
@Suite(.serialized) struct LookingFaces {
    // MARK: How they're drawn

    /// Each shape in each hue, on both grounds a face stands on: every pixel
    /// is its hue whole or the ground, so its edges are sharp.
    @Test(arguments: [ColorScheme.dark, .light])
    func eachShapeIsDrawnInEachHue(scheme: ColorScheme) throws {
        let pixel = Pixel.row
        for ground in [Paint.canvas, .panel] {
            let grid = VStack(alignment: .leading, spacing: Space.s) {
                ForEach(FaceShape.allCases, id: \.self) { shape in
                    HStack(spacing: Space.s) {
                        ForEach(Hue.allCases, id: \.self) { hue in
                            FaceView(look: Look(shape: shape, hue: hue), pixel: pixel)
                        }
                    }
                }
            }
            let drawn = try draw(grid, on: ground, scheme)
            let step = CGSize(
                width: CGFloat(Pixels.width) * pixel + Space.s,
                height: CGFloat(Pixels.height) * pixel + Space.s)
            for (down, shape) in FaceShape.allCases.enumerated() {
                for (across, hue) in Hue.allCases.enumerated() {
                    var wrong = 0
                    for (y, row) in shape.pixels().rows.enumerated() {
                        for (x, isDrawn) in row.enumerated() {
                            let its = CGRect(
                                x: Space.margin + CGFloat(across) * step.width + CGFloat(x) * pixel,
                                y: Space.margin + CGFloat(down) * step.height + CGFloat(y) * pixel,
                                width: pixel, height: pixel)
                            let paint = isDrawn ? Paint(hue) : ground
                            if !drawn.isOnly(paint, in: its, scheme) { wrong += 1 }
                        }
                    }
                    #expect(wrong == 0, "\(shape) in \(hue) on \(ground), \(scheme)")
                }
            }
        }
    }

    /// The twelve at each size they have, with their eyes as they move. Only
    /// to look at.
    @Test(arguments: [ColorScheme.dark, .light])
    func theTwelveForLooking(scheme: ColorScheme) throws {
        let all = Array(zip(FaceShape.allCases, Hue.allCases))
        let sheet = VStack(alignment: .leading, spacing: Space.l) {
            ForEach(all, id: \.0) { shape, hue in
                HStack(spacing: Space.xxl) {
                    ForEach([Pixel.page, Pixel.list, Pixel.row, Pixel.name], id: \.self) { pixel in
                        FaceView(look: Look(shape: shape, hue: hue), pixel: pixel)
                    }
                    ForEach([Eyes.leftClosed, .rightClosed], id: \.self) { eyes in
                        FacePixels(pixels: shape.pixels(eyes), pixel: Pixel.list)
                            .fill(Paint(hue)).fixedSize()
                    }
                    Text(verbatim: "\(shape) \(hue)")
                        .type(.subheadlineSemibold)
                        .foregroundStyle(Paint(hue))
                }
            }
        }
        let drawn = try draw(sheet, on: .canvas, scheme)
        #expect(Hue.allCases.allSatisfy { drawn.has(Paint($0), scheme) })
        try drawn.keep("faces-\(scheme == .dark ? "dark" : "light")")
    }

    /// The ring of who isn't known has its middle where a face's is, whatever
    /// height the lines around it have. It was drawn 2 points too high.
    @Test func theRingStandsWhereAFaceDoes() throws {
        let middle = { (drawn: Drawn, across: Range<CGFloat>) in
            let high = CGFloat(drawn.image.height) / CGFloat(Drawn.scale)
            let step = 1 / CGFloat(Drawn.scale)
            let ink = stride(from: 0, to: high, by: step).filter { y in
                let row = CGRect(
                    x: across.lowerBound, y: y, width: across.upperBound - across.lowerBound, height: step)
                return !drawn.isOnly(.canvas, in: row)
            }
            return (try #require(ink.first) + #require(ink.last) + step) / 2
        }
        // Beside a name, against its capitals.
        let words = HStack(alignment: .firstTextBaseline, spacing: Space.s) {
            InlineFace(look: nil, face: .subheadline)
            Text(verbatim: "HHH")
        }
        let line = try draw(words.type(.subheadline), on: .canvas, .dark)
        let side = Space.margin + CGFloat(Pixels.width) * Pixel.name
        let end = CGFloat(line.image.width) / CGFloat(Drawn.scale)
        let off = try middle(line, 0..<side) - middle(line, side + Space.s..<end)
        #expect(abs(off) <= 0.5, "\(off) too low")
        // And alone, in the middle of a face's box.
        for face in [Typeface.subheadline, .body, .reading] {
            for pixel in [Pixel.name, Pixel.row, Pixel.page] {
                let drawn = try draw(FaceView(look: nil, pixel: pixel).type(face), on: .canvas, .dark)
                let box = Space.margin + CGFloat(Pixels.height) * pixel / 2
                let off = try middle(drawn, 0..<CGFloat(drawn.image.width) / CGFloat(Drawn.scale)) - box
                #expect(abs(off) <= 0.5, "\(pixel) in \(face): \(off) too low")
            }
        }
    }

    private func draw(_ view: some View, on ground: Paint, _ scheme: ColorScheme) throws -> Drawn {
        let renderer = ImageRenderer(
            content: view.padding(Space.margin).background(ground)
                .environment(\.colorScheme, scheme).environment(\.dynamicTypeSize, .large))
        renderer.scale = CGFloat(Drawn.scale)
        return try Drawn(#require(renderer.cgImage))
    }

    // MARK: When they look

    /// Every face changes at the same moments, whenever it came.
    @Test func allLookInStep() {
        let moments = { (start: Double, isLooking: Bool) in
            let at = Date(timeIntervalSinceReferenceDate: start)
            return Array(LookingTimes(isLooking: isLooking).entries(from: at, mode: .normal).prefix(9))
        }
        let begins = Double(Int(820_000_000 / (4 * Motion.look))) * 4 * Motion.look
        let whole = moments(begins, true)
        #expect(
            whole.map(Eyes.init) == [
                .open, .leftClosed, .open, .rightClosed, .open, .leftClosed, .open, .rightClosed, .open,
            ])
        let late = moments(begins + 0.3, true)
        #expect(late.map(Eyes.init) == whole.map(Eyes.init))
        #expect(late.dropFirst() == whole.dropFirst())
        #expect(moments(begins, false).count == 1, "a still one is drawn once")
    }

    /// The three ways its eyes are, or one.
    private let looks = 3
    private let moving = Setting.dark.with { $0.isStill = false }

    @Test func onItsPageABotsFaceLooksWhileItWorks() async throws {
        let link = StagedLink()
        let demo = try await Demo(link: link)
        for (bot, count) in [("developer", looks), ("mobile", looks), ("qa", 1), ("lead", 1)] {
            #expect(try await page(bot, demo.session, moving, wanted: count).ways == count, "\(bot)")
        }
        #expect(try await page("developer", demo.session, .dark).ways == 1, "Reduce Motion")
        link.lose(.macAway)
        try await until { demo.session.reach != nil }
        #expect(try await page("developer", demo.session, moving).ways == 1, "nobody knows now")
    }

    /// While its page is open. It's how the run stands that says so, whatever
    /// its status: one that waits for another bot's answer works.
    @Test func aFaceBeginsAndStopsWithTheWork() async throws {
        let link = StagedLink()
        let demo = try await Demo(link: link)
        let shown = try await page("lead", demo.session, moving)
        #expect(shown.ways == 1)
        for (status, standing, count) in [
            ("running", "working", looks), ("waiting", "asks_you", 1), ("waiting", "working", looks),
            ("running", "queued", 1),
        ] {
            link.answer(.runList, """
                [{"id": "r", "number": 900, "bot": "lead", "status": "\(status)",
                  "standing": "\(standing)", "channel": "all",
                  "created_at_ms": 1798109000000, "updated_at_ms": 1798109000000}]
                """)
            demo.store.retry([.runs])
            await demo.session.settled()
            try await shown.stage.settle()
            let ways = try await shown.stage.ways(in: [shown.face], wanted: [count])
            #expect(ways == [count], "\(status), \(standing)")
        }
    }

    /// With the skeleton, and not before it. A read that failed ends it.
    @Test func aFaceLooksWhileItsPageLoads() async throws {
        let link = StagedLink(held: [.runList])
        let session = Session(link: link, clock: .demo(), grace: .zero)
        session.start()
        try await until { session.shown?.bots.value != nil && session.shown?.projects.value != nil }
        for setting in [Setting.dark, .light] {
            let still = try await page("lead", session, setting)
            #expect(still.ways == 1, "Reduce Motion")
            let drawn = try still.stage.picture()
            try drawn.keep("bot-loading-still-\(setting.name)")
            let gap = CGRect(x: Space.margin + Space.lead + 2, y: 200, width: 6, height: 300)
            #expect(
                drawn.has(.raised, in: gap, setting.scheme), "its rows have no lead, so nor has the skeleton")
            let shown = try await page(
                "lead", session, setting.with { $0.isStill = false }, wanted: looks)
            #expect(shown.ways == looks, "\(setting.name)")
        }
        let early = moving.with { $0.pause = .seconds(3_600) }
        #expect(try await page("lead", session, early).ways == 1)

        let failing = StagedLink()
        failing.refuse(.runList, "try in a moment")
        let demo = try await Demo(link: failing)
        try #require(demo.store.runs.value == nil && demo.store.runs.problem != nil)
        #expect(try await page("lead", demo.session, moving).ways == 1)
        let working = try await page("developer", demo.session, moving, wanted: looks)
        #expect(working.ways == looks, "it works all the same")
    }

    /// Who the bot is may come after the skeleton: its face looks at once,
    /// and doesn't wait a second time.
    @Test func aFaceThatComesAfterTheSkeletonLooksAtOnce() async throws {
        let link = StagedLink(held: [.botList, .runList])
        let session = Session(link: link, clock: .demo(), grace: .zero)
        session.start()
        try await until { session.shown?.projects.value != nil }
        let setting = moving.with { $0.pause = .seconds(6) }
        let stage = try await stage(.bot("lead"), .bots, session, setting)
        let rows = CGRect(x: Space.margin, y: Stage.bar, width: 200, height: 200)
        try await until { try stage.picture().has(.raised, in: rows) }

        let came = ContinuousClock.now
        link.release(.botList)
        try await until { session.shown?.bots.value != nil }
        let face = try await self.face(of: "lead", on: stage)
        // Its first movement ends the time: to count the ways takes longer
        // the busier the Mac is.
        let first = try stage.picture().pixels(face)
        try await until { try stage.picture().pixels(face) != first }
        #expect(ContinuousClock.now - came < setting.pause, "it waited again")
        #expect(try await stage.ways(in: [face], wanted: [looks]) == [looks])
    }

    /// Whoever comes back to a page that still loads finds its skeleton
    /// there: it doesn't wait a second time.
    @Test func aSkeletonIsStillThereWhenItsPageComesBack() async throws {
        let demo = try await Demo()
        let turns = Turns()
        let stage = try await Stage(TurnedPages(turns: turns), of: demo.session)
        // Under the tabs' own switch, which has the skeleton's color.
        let rows = CGRect(x: Space.margin, y: 200, width: 200, height: 500)
        try await until { try stage.picture().has(.raised, in: rows) }

        turns.isAway = true
        try await until { try !turns.isShown && !stage.picture().has(.raised, in: rows) }
        // A second wait would never end.
        turns.pause = .seconds(3_600)
        turns.isAway = false
        try await until { turns.isShown }
        try await stage.settle()
        #expect(try stage.picture().has(.raised, in: rows))
    }

    /// In a list only a face whose row says "working" does.
    @Test(arguments: [Scene.bots, .shop, .activity])
    func inAListAFaceLooksWhereItsRowSaysWorking(scene: Scene) async throws {
        let demo = try await Demo()
        let stage = try await stage(scene.place, scene.tab, demo.session, moving)
        let rows = try await stage.heard().filter {
            $0.role == "AXButton" && $0.frame.minX == Space.margin && $0.frame.maxY < 700
        }
        let working = rows.map { $0.label.contains(", working") }
        #expect(working.contains(true) && working.contains(false))
        let faces = rows.map { row in
            CGRect(x: row.frame.minX, y: row.frame.minY, width: Fixed.botLead, height: row.frame.height)
        }
        let wanted = working.map { $0 ? looks : 1 }
        #expect(try await stage.ways(in: faces, wanted: wanted) == wanted)
    }

    /// Over a reply being written it looks, and before its first word in the
    /// run's own line. That of who wrote the card is still.
    @Test func inAChatTheRunsOneFaceLooks() async throws {
        let demo = try await Demo()
        let stage = try await stage(.card(86), .projects, demo.session, moving)
        let heard = try await stage.heard()
        let who = try #require(heard.last { $0.label.hasPrefix("mobile, ") }).frame
        let author = try #require(
            heard.first { $0.label == "What the card asks for, written by lead" }).frame
        let line = try #require(heard.first { $0.label.hasPrefix("working, ") }).frame
        let wanted = [looks, 1, 1]
        #expect(try await stage.ways(in: [who, author, line].map(face), wanted: wanted) == wanted)

        let wordless = try await Demo(link: StagedLink(answers: [.channelHistory: "[]"], isWriting: false))
        for (setting, count) in [(moving, looks), (.dark, 1)] {
            let stage = try await self.stage(.card(86), .projects, wordless.session, setting)
            let line = try #require(
                try await stage.heard().first { $0.label.hasPrefix("mobile, working") })
            let ways = try await stage.ways(in: [face(line.frame)], wanted: [count])
            #expect(ways == [count], "\(setting.isStill)")
        }
    }

    // MARK: Looking at them

    /// Where a face stands before the words of a line.
    private func face(_ line: CGRect) -> CGRect {
        CGRect(
            x: line.minX, y: line.minY, width: CGFloat(Pixels.width) * Pixel.name, height: line.height)
    }

    /// Where a bot's face stands on its page.
    private func face(of bot: String, on stage: Stage) async throws -> CGRect {
        let name = try #require(try await stage.heard().first { $0.label == bot }).frame
        let side = CGFloat(Pixels.width) * Pixel.page
        try #require(name.minX == Space.margin + side + Space.l)
        return CGRect(x: Space.margin, y: Stage.bar, width: side, height: side)
    }

    /// `wanted` is in how many ways its face should be drawn.
    private func page(
        _ bot: String, _ session: Session, _ setting: Setting, wanted: Int = 1
    ) async throws -> (stage: Stage, face: CGRect, ways: Int) {
        let stage = try await stage(.bot(bot), .bots, session, setting)
        let face = try await face(of: bot, on: stage)
        let ways = try await stage.ways(in: [face], wanted: [wanted])
        return (stage, face, try #require(ways.first))
    }

    private func stage(
        _ place: Place?, _ tab: Tabs, _ session: Session, _ setting: Setting
    ) async throws -> Stage {
        let whereabouts = Whereabouts()
        whereabouts.tap(tab)
        guard let place else {
            return try await Stage(
                FirstScreen(session: session, tab: tab), of: session, setting, whereabouts)
        }
        return try await Stage(
            PushedScreen(session: session, place: place, tab: tab), of: session, setting,
            whereabouts, at: place)
    }
}

/// What a test changes of `TurnedPages`.
@MainActor @Observable
private final class Turns {
    var isAway = false
    var pause = Duration.zero
    /// Whether the page that loads is on the screen.
    var isShown = false
}

/// A page that loads, and another to go to and come back from. The first
/// keeps its state meanwhile, as a page under a pushed one does.
private struct TurnedPages: View {
    @Bindable var turns: Turns

    var body: some View {
        TabView(selection: $turns.isAway) {
            Tab(value: false) {
                Skeleton()
                    .environment(\.skeletonPause, turns.pause)
                    .onAppear { turns.isShown = true }
                    .onDisappear { turns.isShown = false }
            }
            Tab(value: true) { Color.clear }
        }
    }
}

extension Stage {
    /// In how many ways each area is drawn while a looking face goes round
    /// once. A held-up main thread can miss a step, so it's the steps with
    /// enough pictures that count, and not the time. It can also draw a step
    /// late, when its pictures still show the one before: so it goes on while
    /// an area was seen in fewer ways than `wanted`.
    fileprivate func ways(in areas: [CGRect], wanted: [Int]) async throws -> [Int] {
        var seen = areas.map { _ in Set<[UInt32]>() }
        var pictures = [0, 0, 0, 0]
        for _ in 0..<400
        where pictures.contains(where: { $0 < 3 }) || zip(seen, wanted).contains(where: { $0.count < $1 }) {
            let step = LookingTimes.step(at: .now)
            let drawn = try picture()
            for (at, area) in areas.enumerated() { seen[at].insert(drawn.pixels(area)) }
            if LookingTimes.step(at: .now) == step { pictures[step % 4] += 1 }
            try await Task.sleep(for: .milliseconds(50))
        }
        try #require(pictures.allSatisfy { $0 >= 3 }, "too few pictures of a step: \(pictures)")
        return seen.map(\.count)
    }
}
