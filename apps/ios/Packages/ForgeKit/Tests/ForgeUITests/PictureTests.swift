import ForgeWire
import SwiftUI
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI

/// A screen by its mockup's name: a tab's first, or what it opens.
struct Scene: Equatable, CustomTestStringConvertible {
    let name: String
    let tab: Tabs
    var place: Place?

    var testDescription: String { name }

    static let waiting = Scene(name: "waiting", tab: .waiting)
    static let projects = Scene(name: "projects", tab: .projects)
    static let bots = Scene(name: "bots", tab: .bots)
    static func project(_ project: String) -> Scene {
        Scene(name: "project", tab: .projects, place: .project(project))
    }
    static let shop = project("shop")
    static let bot = Scene(name: "bot", tab: .bots, place: .bot("developer"))
    static let activity = Scene(name: "activity", tab: .bots, place: .activity)
    static let used = Scene(name: "used", tab: .bots, place: .used)
    /// Each tab, and what stands behind it in rows.
    static let all = [waiting, projects, shop, bots, bot, activity, used]
}

/// The tabs drawn on a Mac at a phone's size. They aren't compared with a
/// kept picture: a Mac sets type otherwise than a phone, and the system's
/// bar isn't in them (docs/spec-ios.md §12.1). What's checked is that a
/// screen has its colors and its measures; `FORGE_SHOTS=<folder>` keeps the
/// pictures for looking.
@MainActor
@Suite(.serialized) struct Pictures {
    @Test(arguments: [
        (Scene.waiting, [], []), (.projects, [], []),
        (.shop, [.good, .badSoft], [.lime, .teal, .rose]),
        (.bots, [.good, .badSoft], [.orchid, .teal, .lime, .violet, .rose, .sky]),
        (.bot, [.good, .badSoft], [.lime]),
        (.activity, [.badSoft, .good], [.lime, .teal, .rose, .violet]), (.used, [], []),
    ] as [(Scene, [Paint], [Hue])])
    func eachScreenIsDrawnInItsColors(scene: Scene, paints: [Paint], faces: [Hue]) async throws {
        let session = try await Demo().session
        for setting in Setting.drawn {
            let drawn = try await stage(scene, session, setting).picture()
            try drawn.keep("\(scene.name)-\(setting.name)")
            // The largest text leaves room for the first rows only.
            let isWhole = setting.size == .large && setting.name != "375"
            let all = isWhole ? paints : []
            #expect(!isWhole || faces.allSatisfy(drawn.hasFace), "\(scene), \(setting.name)")
            let missing = ([.canvas, .text, .muted, .accentFill, .field, .raised] + all)
                .filter { !drawn.has($0, setting.scheme) }
            #expect(missing == [], "\(scene), \(setting.name)")
            expectOneLine(drawn, setting, scene)
        }
    }

    /// The Mac allows it still: no row for a lead, and nothing says there is
    /// one. Its one project has nothing to say.
    @Test func aFactoryWithoutALeadSaysSoNowhere() async throws {
        let session = try await Demo(factory: "notes-app").session
        for (scene, says, hint) in [
            (
                Scene(name: "factory-chat", tab: .bots, place: .factorysChat), ["Nothing here yet."],
                "Name a bot with @"
            ),
            (.projects, ["Projects", "notes-app"], "Name a bot with @"),
            (
                .project("notes-app"), ["Chat", "No cards yet. Write to notes-app for a first one."],
                "Write to the project notes-app, or to a bot with @"
            ),
        ] {
            for setting in Setting.all {
                let stage = try await stage(scene, session, setting)
                let heard = try await stage.heard()
                #expect(heard.prefix(says.count).map(\.label) == says, "\(scene)")
                let prompts = heard.filter { $0.role == "AXTextField" }.map(\.label)
                #expect(prompts == [hint], "\(scene)")
                if setting.size == .large, scene.name != "factory-chat" {
                    let row = heard[scene == .projects ? 1 : 0].frame
                    #expect(row.height == 46, "a row of one line")
                    // Under the page's name, or first under the bar.
                    let over = scene == .projects ? heard[0].frame.maxY + Space.s : Stage.bar
                    #expect(row.minY == over, "\(scene)")
                }
                try stage.picture().keep("\(scene.name)-no-lead-\(setting.name)")
            }
        }
    }

    @Test func theEndOfEachTabClearsTheDock() async throws {
        let session = try await Demo().session
        let largestLight = Setting.largest.with {
            $0.name = "light-ax3"
            $0.scheme = .light
        }
        for scene in Scene.all {
            for setting in Setting.all + [.narrow, largestLight] {
                let stage = try await stage(scene, session, setting)
                let atTop = try stage.picture()
                let gone = try await stage.scroll()
                let drawn = try stage.picture()
                // The projects and a project fit at the usual size: only the largest
                // text brings each tab to a real end.
                if setting.size.isAccessibilitySize {
                    #expect(gone > 0, "\(scene) \(setting.name)")
                } else if gone <= 0 {
                    #expect(drawn.looksLike(atTop), "\(scene) \(setting.name) fits, and moved")
                }
                try drawn.keep("\(scene.name)-end-\(setting.name)")
                // The dock begins 146 from the foot with one line of text.
                let dock = setting.screen.height - max(setting.foot, Space.s) - Space.tap
                    - Space.m - drawn.promptHeight(setting.scheme)
                // The foot of a "y" hangs a hair under its line at the largest.
                let room = Space.xxl - 1
                let over = CGRect(
                    x: 0, y: dock - room, width: setting.screen.width, height: room)
                #expect(drawn.isOnly(.canvas, in: over, setting.scheme), "\(scene) \(setting.name)")
            }
        }
    }

    @Test func aFirstLoadHasItsNameAndTheDockAtOnceAndThenThreeRows() async throws {
        #expect(EnvironmentValues().skeletonPause == .milliseconds(400))
        let held: Set<StagedLink.Method> = [
            .botList, .projectList, .approvalList, .boardShow, .runList, .channelHistory,
        ]
        let session = Session(link: StagedLink(held: held), clock: .demo(), grace: .zero)
        session.start()
        try await until { session.shown != nil }
        for scene in [Scene.waiting, .projects, .shop, .bots, .activity] {
            for setting in Setting.all {
                let list = CGRect(x: 0, y: 180, width: setting.screen.width, height: 400)
                if setting.size == .large {
                    let early = setting.with { $0.pause = .seconds(3_600) }
                    let before = try await self.stage(scene, session, early).picture()
                    #expect(before.isOnly(.canvas, in: list, setting.scheme))
                    #expect(before.has(.text, setting.scheme))
                }
                let stage = try await stage(scene, session, setting)
                let drawn = try stage.picture()
                #expect(!drawn.isOnly(.canvas, in: list, setting.scheme))
                #expect(drawn.has(.text, setting.scheme))
                expectOneLine(drawn, setting, scene)
                #expect(!drawn.hasMark(.accentFill, setting.scheme), "no count until it's known")
                let hint = try await stage.heard().first { $0.role == "AXTextField" }
                #expect(
                    hint?.label == (scene == .shop
                        ? "Write to the project shop, or to a bot with @"
                        : "Write to the lead, or to another bot with @"))
                try drawn.keep("\(scene.name)-loading-\(setting.name)")
            }
        }
    }

    @Test func anEmptyBoardAndFactorySayWhomToTell() async throws {
        let project = """
            [{"name": "shop", "about": "The web shop", "bots": [], "answers": "lead", "open": 0,
              "waits": false, "last_at_ms": 0, "quiet": false, "main": true}]
            """
        let link = StagedLink(answers: [
            .botList: """
            [{"id": "lead", "name": "lead", "description": "Plans the work and writes the cards",
              "face": {"shape": 9, "hue": 0}, "status": "idle", "run": null, "notes": 0},
             {"id": "developer", "name": "developer", "description": "Builds what the cards say",
              "face": {"shape": 3, "hue": 4}, "status": "idle", "run": null, "notes": 0}]
            """,
            .projectList: project, .runList: "[]", .approvalList: "[]", .routineList: Self.noRoutines,
            .boardShow: Self.noCards, .channelHistory: "[]",
        ])
        let session = try await Demo(link: link).session
        for (scene, name, says) in [
            (Scene.shop, "project-empty",
             ["Chat, new messages", "No cards yet. Write to shop for a first one.",
              "About. The web shop. Opens its instructions."]),
            (.activity, "activity-empty",
             ["Nothing is going on. Tell lead what you want built.", "Routines, 0"]),
            (.waiting, "waiting-empty", ["Waiting", "Nothing waits for you."]),
            // It's never empty: only the main project, and none that's quiet.
            (.projects, "projects-one", ["Projects", "shop, The web shop, new messages"]),
        ] {
            for setting in Setting.drawn {
                let stage = try await stage(scene, session, setting)
                let heard = try await stage.heard().filter { $0.role != "AXTabGroup" }
                #expect(heard.prefix(says.count).map(\.label) == says, "\(scene), \(setting.name)")
                #expect(!heard.contains { $0.label.contains("quiet") }, "no line for none")
                let drawn = try stage.picture()
                #expect(!drawn.hasMark(.accentFill, setting.scheme), "nothing waits")
                expectOneLine(drawn, setting, scene)
                try drawn.keep("\(name)-\(setting.name)")
            }
        }
    }

    /// Nobody would get what's written.
    @Test func aFactoryWithoutBotsHasNoPrompt() async throws {
        let link = StagedLink(answers: [.botList: "[]", .runList: "[]"])
        let session = try await Demo(link: link).session
        for scene in Scene.all where scene != .bot {
            let stage = try await stage(scene, session, .dark)
            #expect(try stage.picture().promptHeight(.dark) == 0, "\(scene)")
        }
    }

    @Test func aFailedReadStandsOverWhatWasThere() async throws {
        let link = StagedLink()
        let demo = try await Demo(link: link)
        let words = "the factory acme is being loaded again; try in a moment"
        for method in [StagedLink.Method.projectList, .boardShow, .runList, .approvalList] {
            link.refuse(method, words)
        }
        demo.store.retry([.projects, .board(project: "shop"), .runs, .asks])
        await demo.session.settled()
        for (scene, stays) in [
            (Scene.projects, "shop, needs you, 8 cards left, new messages"),
            (.shop, "#83 Semicolons, not commas, developer, working"),
            (.bots, "qa, card 85, Check the file in Excel, needs you"),
            (.activity, "#40 Apple Pay on the web, designer, needs you, 6 min"),
        ] {
            for setting in Setting.all {
                let stage = try await stage(scene, demo.session, setting)
                let heard = try await stage.heard()
                let said = try #require(heard.first { $0.label == words }, "\(scene)")
                let again = try #require(heard.first { $0.label == "Try again" }, "\(scene)")
                if setting.size.isAccessibilitySize {
                    #expect(again.frame.minY - said.frame.maxY == Space.m, "\(scene)")
                    #expect(again.frame.height >= Space.tap)
                }
                let drawn = try stage.picture()
                expectOneLine(drawn, setting, scene)
                // Its mark is the soft red of what failed, before the words.
                let mark = CGRect(
                    x: Space.margin, y: said.frame.minY, width: Space.lead,
                    height: Measures(setting.size).subheadline.line)
                #expect(drawn.has(.badSoft, in: mark, setting.scheme), "\(scene), \(setting.name)")
                #expect(!drawn.has(.bad, in: mark, setting.scheme), "\(scene), \(setting.name)")
                #expect(heard.contains { $0.label == stays } || setting.size != .large, "\(scene)")
                try drawn.keep("\(scene.name)-failed-\(setting.name)")
            }
        }
    }

    @Test(arguments: [Why.macAway, .relayAway, .offline, .tooMany])
    func theReachLineStandsOverEverything(why: Why) async throws {
        let link = StagedLink()
        let session = try await Demo(link: link).session
        link.lose(why)
        try await until { session.reach != nil }
        for scene in why == .macAway ? Scene.all : [.projects] {
            for setting in Setting.all {
                let stage = try await stage(scene, session, setting)
                let head = try #require(session.reach).head
                let heard = try await stage.heard()
                let first = heard.first
                #expect(first?.label.hasPrefix(head) == true, "\(scene)")
                let drawn = try stage.picture()
                expectOneLine(drawn, setting, scene)
                let state = why == .macAway ? "mac-away" : "\(why)"
                try drawn.keep("\(scene.name)-\(state)-\(setting.name)")
            }
        }
    }

    /// Amber is only for what asks you here.
    @Test func whatAsksElsewhereIsAGreyTray() throws {
        let draw = { (waits: Bool) in
            let label = FactoryLabel(name: "acme", waitsElsewhere: waits)
                .padding(Space.s)
                .background(Paint.canvas)
                .environment(\.colorScheme, .dark)
            let renderer = ImageRenderer(content: label)
            renderer.scale = CGFloat(Drawn.scale)
            return try Drawn(#require(renderer.cgImage))
        }
        let (with, without) = (try draw(true), try draw(false))
        #expect(!with.has(.accentFill, .dark))
        #expect(with.has(.muted, .dark))
        // The tray's square and the bar's space beside it.
        let wider = CGFloat(with.image.width - without.image.width) / CGFloat(Drawn.scale)
        #expect(wider >= Fixed.elsewhere + Space.xs - 1)
    }

    /// Beside the bar's name, over the prompt's edge, and beside and
    /// under the dock.
    @Test func nothingShowsThroughAtTheEdges() async throws {
        let session = try await Demo().session
        for isSolid in [false, true] {
            for by in stride(from: CGFloat(20), to: 100, by: 11) {
                let stage = try await stage(.activity, session, .dark.with { $0.isSolid = isSolid })
                try await stage.scroll(by: by)
                let drawn = try stage.picture()
                if by == 53 { try drawn.keep("activity-scrolled\(isSolid ? "-solid" : "")") }
                for area in [
                    CGRect(x: 80, y: 0, width: 70, height: Stage.bar),
                    CGRect(x: 252, y: 0, width: 150, height: Stage.bar),
                    CGRect(x: 0, y: Stage.bar - 8, width: 402, height: 8),
                    CGRect(x: 0, y: 720, width: 402, height: 7),
                    CGRect(x: 0, y: 720, width: 15, height: 154),
                    CGRect(x: 0, y: 785, width: 402, height: 10),
                    CGRect(x: 0, y: 841, width: 402, height: 33),
                ] {
                    #expect(drawn.isOnly(.canvas, in: area), "\(area), scrolled \(by)")
                }
            }
        }
    }

    /// A page's first line stands right under the bar, where the fade is
    /// once the list has moved. At rest it has its whole color from its
    /// capitals down.
    @Test func atRestTheFirstLineHasItsWholeColor() async throws {
        let session = try await Demo().session
        for setting in Setting.drawn {
            let drawn = try await stage(.activity, session, setting).picture()
            // The upper half of the line, with its capitals' tops.
            let line = Measures(setting.size).line
            let top = CGRect(
                x: Space.margin, y: setting.head + Stage.bar - Stage.statusBar + Space.m,
                width: setting.screen.width / 2, height: line / 2)
            let whole = try await stage(.activity, session, setting.with { $0.isSolid = true })
                .picture()
            #expect(drawn.has(.muted, in: top, setting.scheme), "\(setting.name)")
            #expect(drawn.looksLike(whole, in: top), "\(setting.name): dimmed")
        }
    }

    /// From `space-l` on the fade is whole: no line reaches the bar's lower
    /// edge in its own color, and without the fade some do.
    @Test func aLineThatScrollsAwayIsGoneByTheBar() async throws {
        let session = try await Demo().session
        let edge = CGRect(x: 0, y: Stage.bar, width: Setting.dark.screen.width, height: Space.xs)
        for by in [Space.l, Space.l + 60] {
            let stage = try await stage(.activity, session, .dark)
            try await stage.scroll(by: by)
            let solid = try await self.stage(.activity, session, .dark.with { $0.isSolid = true })
            try await solid.scroll(by: by)
            let (drawn, whole) = (try stage.picture(), try solid.picture())
            let there = [Paint.text, .muted].filter { whole.has($0, in: edge) }
            #expect(there != [], "no line is at the edge, scrolled \(by)")
            for paint in there {
                #expect(!drawn.has(paint, in: edge), "\(paint), scrolled \(by)")
            }
        }
    }

    static let oneProject = """
        [{"name": "shop", "about": "The web shop", "bots": [], "answers": "lead", "open": 0,
          "waits": false, "last_at_ms": 0, "quiet": false, "main": true}]
        """
    static let noCards = """
        {"columns": [{"column": "backlog", "starts": []}], "cards": []}
        """
    static let noRoutines = """
        {"host": null, "here": true, "this_mac": "m", "paused_at_ms": null, "routines": []}
        """

    // MARK: Drawing

    /// An empty prompt has the height of one line, whatever was drawn before;
    /// of two where its hint wraps, which only the largest sizes make it do.
    func expectOneLine(_ drawn: Drawn, _ setting: Setting, _ scene: Scene) {
        let high = drawn.promptHeight(setting.scheme)
        let wraps = setting.size.isAccessibilitySize && high > setting.prompt
        let more = wraps ? Measures(setting.size).line : 0
        #expect(high == setting.prompt + more, "\(scene), \(setting.name)")
    }

    func at(_ tab: Tabs) -> Whereabouts {
        let whereabouts = Whereabouts()
        if tab != whereabouts.tab { whereabouts.tap(tab) }
        return whereabouts
    }

    func stage(_ scene: Scene, _ session: Session, _ setting: Setting) async throws -> Stage {
        if let place = scene.place {
            return try await Stage(
                PushedScreen(session: session, place: place, tab: scene.tab), of: session, setting,
                at(scene.tab), at: place)
        }
        return try await Stage(
            FirstScreen(session: session, tab: scene.tab), of: session, setting, at(scene.tab))
    }
}
