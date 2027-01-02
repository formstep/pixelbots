import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI

/// How a face is drawn, and which of them live (apps/ios/DESIGN.md, Faces).
@MainActor
@Suite(.serialized) struct LivingFaces {
    // MARK: How they're drawn

    /// Each shape in each hue, on both grounds a face stands on: every pixel
    /// is one of its tones whole or the ground, so its edges are sharp.
    @Test(arguments: [ColorScheme.dark, .light])
    func eachShapeIsDrawnInEachHue(scheme: ColorScheme) throws {
        let side = CGFloat(Pixels.width) * Pixel.row
        let pixel = side / CGFloat(Creature.side)
        let step = CGSize(width: side + Space.s, height: side - 2 * pixel + Space.s)
        for ground in [Paint.canvas, .panel] {
            let grid = VStack(alignment: .leading, spacing: Space.s) {
                ForEach(FaceShape.allCases, id: \.self) { shape in
                    HStack(spacing: Space.s) {
                        ForEach(Hue.allCases, id: \.self) { hue in
                            FaceView(look: Look(shape: shape, hue: hue), pixel: Pixel.row)
                        }
                    }
                }
            }
            let drawn = try draw(grid, on: ground, scheme)
            for (down, shape) in FaceShape.allCases.enumerated() {
                for (across, hue) in Hue.allCases.enumerated() {
                    let look = Look(shape: shape, hue: hue)
                    var wrong = 0
                    // Its first row and its last are empty, and not drawn.
                    for (y, row) in look.creature.pixels().dropFirst().dropLast().enumerated() {
                        for (x, ink) in row.enumerated() {
                            let its = drawn.pixels(
                                CGRect(
                                    x: Space.margin + CGFloat(across) * step.width + CGFloat(x) * pixel,
                                    y: Space.margin + CGFloat(down) * step.height + CGFloat(y) * pixel,
                                    width: pixel, height: pixel))
                            let wanted = ink.map { hex(CreatureTones(hue)[$0]) }
                                ?? drawn.hex(of: ground, scheme)
                            if !its.allSatisfy({ Drawn.isNear($0, wanted) }) { wrong += 1 }
                        }
                    }
                    #expect(wrong == 0, "\(shape) in \(hue) on \(ground), \(scheme)")
                }
            }
        }
    }

    private func hex(_ color: Color) -> UInt32 {
        let is8 = { (part: Float) in UInt32((part * 255).rounded()) }
        let color = color.resolve(in: EnvironmentValues())
        return is8(color.red) << 16 | is8(color.green) << 8 | is8(color.blue)
    }

    /// The twelve at each size they have, and all they do. Only to look at.
    @Test(arguments: [ColorScheme.dark, .light])
    func theTwelveForLooking(scheme: ColorScheme) throws {
        let all = Array(zip(FaceShape.allCases, Hue.allCases))
        let sheet = VStack(alignment: .leading, spacing: Space.l) {
            ForEach(all, id: \.0) { shape, hue in
                let look = Look(shape: shape, hue: hue)
                HStack(spacing: Space.xxl) {
                    ForEach([Pixel.page, Pixel.list, Pixel.row, Pixel.name], id: \.self) { pixel in
                        FaceView(look: look, pixel: pixel)
                    }
                    ForEach(Creature.Moment.allCases, id: \.self) { moment in
                        FaceView(look: look, pixel: Pixel.list, works: true)
                            .environment(\.heldMoments, [.working: moment])
                    }
                    Text(verbatim: "\(shape) \(hue)")
                        .type(.subheadlineSemibold)
                        .foregroundStyle(Paint(hue))
                }
            }
        }
        let drawn = try draw(sheet, on: .canvas, scheme)
        #expect(Hue.allCases.allSatisfy { drawn.has(Paint($0), scheme) && drawn.hasFace($0) })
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

    // MARK: Which live

    private typealias Life = CreatureView.Life

    /// A page with its faces open-eyed, but for those of one kind, which shut
    /// their eyes.
    private func setting(shut: Life?, isStill: Bool = false) -> Setting {
        Setting.dark.with {
            $0.isStill = isStill
            $0.held = [.awake: .still, .working: .still]
            if let shut { $0.held[shut] = .shut }
        }
    }

    /// How each face lives, by which of three pictures it shuts its eyes in.
    private func lives(
        on place: Place?, _ tab: Tabs, _ session: Session, isStill: Bool = false,
        in areas: @escaping (Stage) async throws -> [CGRect]
    ) async throws -> [Life] {
        let drawn = { (shut: Life?) in
            let stage = try await self.stage(place, tab, session, self.setting(shut: shut, isStill: isStill))
            return (try stage.picture(), try await areas(stage))
        }
        let (open, faces) = try await drawn(nil)
        let (awake, _) = try await drawn(.awake)
        let (works, _) = try await drawn(.working)
        return faces.map { face in
            !works.looksLike(open, in: face) ? .working : !awake.looksLike(open, in: face) ? .awake : .still
        }
    }

    @Test func onItsPageABotsFaceIsAwakeAndAtWorkWhileItsBotIs() async throws {
        let link = StagedLink()
        let demo = try await Demo(link: link)
        let life = { (bot: String, isStill: Bool) in
            try await self.lives(on: .bot(bot), .chats, demo.session, isStill: isStill) {
                [try await self.face(of: bot, on: $0)]
            }
        }
        for (bot, its) in [("backend-developer", Life.working), ("mobile", .working), ("tester", .awake), ("lead", .awake)] {
            #expect(try await life(bot, false) == [its], "\(bot)")
        }
        #expect(try await life("backend-developer", true) == [.still], "Reduce Motion")
        link.lose(.macAway)
        try await until { demo.session.reach != nil }
        #expect(try await life("backend-developer", false) == [.still], "nobody knows now")
    }

    /// While its page is open. It's how the run stands that says so, whatever
    /// its status: one that waits for another bot's answer works.
    @Test func aFaceBeginsAndStopsWithTheWork() async throws {
        let link = StagedLink()
        let demo = try await Demo(link: link)
        let stage = try await stage(.bot("lead"), .chats, demo.session, setting(shut: .working))
        let face = try await face(of: "lead", on: stage)
        let open = try stage.picture()
        for (status, standing, works) in [
            ("running", "working", true), ("waiting", "asks_you", false), ("waiting", "working", true),
            ("running", "queued", false),
        ] {
            link.answer(.runList, """
                [{"id": "r", "number": 900, "bot": "lead", "status": "\(status)",
                  "standing": "\(standing)", "channel": "all",
                  "created_at_ms": 1798109000000, "updated_at_ms": 1798109000000}]
                """)
            demo.store.retry([.runs])
            await demo.session.settled()
            try await stage.settle()
            #expect(try stage.picture().looksLike(open, in: face) != works, "\(status), \(standing)")
        }
    }

    /// Its rows have no lead, so nor has the skeleton.
    @Test(arguments: [Setting.dark, .light])
    func aBotsPageLoadsWithoutLeads(setting: Setting) async throws {
        let session = Session(link: StagedLink(held: [.runList]), clock: .demo(), grace: .zero)
        session.start()
        try await until { session.shown?.bots.value != nil && session.shown?.projects.value != nil }
        let drawn = try await stage(.bot("lead"), .chats, session, setting).picture()
        try drawn.keep("bot-loading-\(setting.name)")
        let gap = CGRect(x: Space.margin + Space.lead + 2, y: 200, width: 6, height: 300)
        #expect(drawn.has(.raised, in: gap, setting.scheme))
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

    /// Work rows identify their author with a still face; the moving tiles
    /// beside the state, rather than the face, say the work is going on.
    @Test(arguments: [(Scene.shop, CreatureView.Life.still)])
    func inAListAFaceIsAtWorkWhereItsRowSaysWorking(scene: Scene, others: CreatureView.Life) async throws {
        let demo = try await Demo()
        let cards = PhoneProjectWork(try #require(demo.store[board: "shop"].value)).now
        #expect(cards.count == 5)
        let lives = try await lives(on: scene.place, scene.tab, demo.session) { stage in
            let heard = try await stage.heard()
            let picture = try stage.picture()
            return try cards.map { card in
                // Each row has two actions. Its number stays level with the
                // face even when the title or status takes a second line.
                let link = try #require(heard.first {
                    $0.role == "AXButton" && $0.label == "Open card #\(card.number)"
                })
                let area = CGRect(x: Phone.pageInset, y: link.frame.minY, width: Space.lead, height: Space.tap)
                #expect(!picture.isOnly(.canvas, in: area), "missing face for #\(card.number)")
                return area
            }
        }
        #expect(lives == cards.map { _ in others })
    }

    /// Over a reply being written it's at work, and before its first word in
    /// the run's own line. That of who wrote the card is still.
    @Test func inAChatTheRunsOneFaceIsAtWork() async throws {
        let demo = try await Demo()
        let its = try await lives(on: .card(86), .chats, demo.session) { stage in
            let heard = try await stage.heard()
            let who = try #require(heard.last { $0.label.hasPrefix("mobile, ") })
            let author = try #require(heard.first { $0.label == "What the card asks for, written by lead" })
            let line = try #require(heard.first { $0.label.hasPrefix("working, ") })
            return [who, author, line].map { self.face($0.frame) }
        }
        #expect(its == [.working, .still, .still])

        let wordless = try await Demo(link: StagedLink(answers: [.channelHistory: "[]"], isWriting: false))
        for (isStill, life) in [(false, Life.working), (true, .still)] {
            let its = try await lives(on: .card(86), .chats, wordless.session, isStill: isStill) { stage in
                [self.face(try #require(try await stage.heard().first { $0.label.hasPrefix("mobile, working") }).frame)]
            }
            #expect(its == [life], "\(isStill)")
        }
    }

    // MARK: Looking at them

    /// Where a face stands before the words of a line.
    private func face(_ line: CGRect) -> CGRect {
        CGRect(
            x: line.minX, y: line.minY, width: CGFloat(Pixels.width) * Pixel.name, height: line.height)
    }

    /// Where a bot's face stands on its page: in the middle, over its name.
    private func face(of bot: String, on stage: Stage) async throws -> CGRect {
        let heard = try await stage.heard()
        let name = try #require(heard.first { $0.label == bot && $0.role == "AXHeading" }).frame
        // The reach line is over it while the Mac isn't there.
        let top = heard.filter { $0.frame.maxY < name.minY }.map(\.frame.maxY).max() ?? Stage.bar
        let size = CGSize(
            width: CGFloat(Pixels.width) * Pixel.page, height: CGFloat(Pixels.height) * Pixel.page)
        try #require(name.midX == Setting.dark.screen.width / 2 && name.minY - top >= size.height)
        return CGRect(
            x: name.midX - size.width / 2, y: name.minY - Space.m - size.height, width: size.width,
            height: size.height)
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
        let store = try #require(session.shown)
        if case .bot(let id) = place {
            // Face animation component tests, independent of the removed
            // bot/card list page. Links now use the selected phone timeline.
            return try await Stage(Page(session, store, tab, needs: [.bots, .runs], problems: [],
                isRead: store.runs.isSettled, hasLead: false, hasPrompt: false
            ) { seen in
                if let bot = store.team.first(where: { $0.id == id }) {
                    BotHead(bot: bot, look: seen.looks[id], works: store.works(bot))
                }
            } content: { _ in }, of: session, setting, whereabouts)
        }
        if case .card(let number) = place {
            return try await Stage(ChatScreen(session: session, store: store, talk: .card(number)),
                of: session, setting, whereabouts)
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
