import ForgeWire
import SwiftUI
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI

/// A screen by its mockup's name: a tab's first, or a project's.
struct Scene: Equatable, CustomTestStringConvertible {
    let name: String
    let tab: Tabs
    var project: String?

    var place: Place? { project.map(Place.project) }
    var testDescription: String { project ?? name }

    static let lead = Scene(name: "travis", tab: .lead)
    static let projects = Scene(name: "projects", tab: .projects)
    static let factory = Scene(name: "factory", tab: .factory)
    static func project(_ project: String) -> Scene {
        Scene(name: "project", tab: .projects, project: project)
    }
    static let shop = project("shop")
    static let csvExport = project("csv-export")
    /// Each tab, and what the projects open.
    static let all = [lead, projects, csvExport, factory]
}

/// The tabs drawn on a Mac at a phone's size. They aren't compared with a
/// kept picture: a Mac sets type otherwise than a phone, and the system's
/// bar isn't in them (docs/spec-ios.md §12.1). What's checked is that a
/// screen has its colors and its measures; `FORGE_SHOTS=<folder>` keeps the
/// pictures for looking.
@MainActor
@Suite(.serialized) struct Pictures {
    @Test(arguments: [
        (Scene.lead, [Paint.botSky]), (.projects, []), (.shop, [.botSky, .botLime]),
        (.csvExport, [.botLime, .botViolet]),
        (.factory, [.badSoft, .good, .botLime, .botViolet, .botRose]),
    ] as [(Scene, [Paint])])
    func eachScreenIsDrawnInItsColors(scene: Scene, paints: [Paint]) async throws {
        let session = try await Demo(project: scene.project).session
        for setting in Setting.drawn {
            let drawn = try await stage(scene, session, setting).picture()
            let name = scene == .shop ? "project-shop" : scene.name
            try drawn.keep("\(name)-\(setting.name)")
            // The largest text leaves room for the first rows only.
            let all = setting.size == .large && setting.name != "375" ? paints : []
            let missing = ([.canvas, .text, .muted, .accentFill, .field, .raised] + all)
                .filter { !drawn.has($0, setting.scheme) }
            #expect(missing == [], "\(name), \(setting.name)")
            expectOneLine(drawn, setting, scene)
        }
    }

    /// Pushed from the projects: its title is in the bar, and its first row
    /// starts right under that.
    @Test func theQuietProjectsAreAPageOfTheirOwn() async throws {
        let session = try await Demo().session
        for setting in Setting.drawn {
            let stage = try await Stage(
                PushedScreen(session: session, place: .quiet, tab: .projects), of: session, setting,
                at(.projects), at: .quiet)
            let heard = try await stage.heard()
            let rows = heard.filter { $0.role == "AXButton" && $0.frame.minX == Space.margin }
            #expect(
                rows.first?.label
                    == "csv-import, 18 December, Shops bring their orders from another system")
            #expect(rows.first?.frame.minY == setting.head + Stage.bar - Stage.statusBar)
            if setting.size == .large {
                #expect(rows.map(\.frame.height) == [70, 70, 70, 70], "\(setting.name)")
            }
            let drawn = try stage.picture()
            expectOneLine(drawn, setting, .projects)
            try drawn.keep("projects-quiet-\(setting.name)")
        }
    }

    /// Its last one can wake while the page is open.
    @Test func thePageOfQuietProjectsSaysWhenNoneIs() async throws {
        let session = try await Demo(factory: "notes-app").session
        for setting in Setting.all {
            let stage = try await Stage(
                PushedScreen(session: session, place: .quiet, tab: .projects), of: session, setting,
                at(.projects), at: .quiet)
            #expect(try await stage.heard().first?.label == "No project is quiet now.")
            try stage.picture().keep("projects-none-quiet-\(setting.name)")
        }
    }

    /// The Mac allows it still: no row for a lead, and nothing says there is
    /// one. Its one project has nothing to say.
    @Test func aFactoryWithoutALeadSaysSoNowhere() async throws {
        let session = try await Demo(factory: "notes-app").session
        for (scene, says) in [
            (Scene.lead, ["Nothing here yet."]),
            (.projects, ["Projects", "notes-app"]),
            (.project("notes-app"), ["Chat", "No cards yet."]),
        ] {
            for setting in Setting.all {
                let stage = try await stage(scene, session, setting)
                let heard = try await stage.heard()
                #expect(heard.prefix(says.count).map(\.label) == says, "\(scene)")
                #expect(heard.contains { $0.label == "Name a bot with @" })
                #expect(heard.contains { $0.role == "AXButton" && $0.label == "#all" }, "its tab")
                if setting.size == .large, scene != .lead {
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

    /// Where the hint doesn't fit on a line, the prompt grows by one.
    @Test func aHintIsNeverCut() async throws {
        let session = try await Demo(factory: "notes-app").session
        let tightest = Setting.narrow.with {
            $0.name = "375-ax5"
            $0.size = .accessibility5
        }
        for (setting, lines) in [
            (Setting.dark, 1), (.narrow, 1), (.largest, 2), (.ax5, 3), (tightest, 3),
        ] as [(Setting, CGFloat)] {
            let drawn = try await stage(.projects, session, setting).picture()
            let high = drawn.promptHeight(setting.scheme)
            // A Mac's line of Body is up to 2 lower than a phone's.
            let line = Measures(setting.size).line
            #expect(abs(high - setting.prompt - (lines - 1) * line) <= 2 * lines, "\(setting.name)")
            try drawn.keep("projects-no-lead-hint-\(setting.name)")
        }
    }

    @Test func theBotsComeLastInEveryState() async throws {
        let bot = { (id: String, name: String, does: String, status: String, run: Int?) in
            """
            {"id": "\(id)", "name": "\(name)", "description": "\(does)", "status": "\(status)",
             "run": \(run.map { "\($0)" } ?? "null"), "notes": 0}
            """
        }
        let bots = [
            bot("lead", "Travis", "Plans the work and writes the cards", "idle", nil),
            bot("developer", "developer", "Builds what the cards say", "waiting", 151),
            bot("designer", "designer", "Draws the screens", "queued", 153),
            bot("reviewer", "reviewer", "Reads every change", "interrupted", 140),
            bot("qa", "qa", "Tests what the others built", "idle", nil),
            bot("ops", "ops", "Keeps the site up", "running", 152),
            bot("writer", "writer", "Writes the docs and the release notes", "idle", nil),
            bot("ios-developer", "ios-developer", "Builds the app", "running", 151),
            bot("retro-bot", "retro-bot", "Looks back after finished work", "idle", nil),
        ]
        let link = StagedLink(answers: [.botList: "[\(bots.joined(separator: ","))]"])
        let session = try await Demo(link: link).session
        for setting in Setting.drawn {
            let stage = try await stage(.factory, session, setting)
            try await stage.scroll()
            let heard = try await stage.heard()
            let said = heard.filter { $0.role == "AXButton" }.map(\.label)
            let last = try #require(said.firstIndex(of: "retro-bot, Looks back after finished work"))
            #expect(said[last + 1] == "Add a picture", "nothing comes after them")
            if setting.size == .large, setting.name != "375" {
                #expect(
                    Array(said[...last].suffix(9)) == [
                        "Travis, Plans the work and writes the cards",
                        "developer, asks you, to run a command", "designer, queued",
                        "reviewer, interrupted", "qa, Tests what the others built",
                        "ops, working, 2 min", "writer, Writes the docs and the release notes",
                        "ios-developer, working, 13 min",
                        "retro-bot, Looks back after finished work",
                    ])
                #expect(heard.contains { $0.role == "AXHeading" && $0.label == "Bots" })
            }
            try stage.picture().keep("factory-bots-\(setting.name)")
        }
    }

    @Test func theEndOfEachTabClearsTheDock() async throws {
        let session = try await Demo().session
        let largestLight = Setting.largest.with {
            $0.name = "light-ax3"
            $0.scheme = .light
        }
        // The lead's chat opens at its end.
        for scene in [Scene.projects, .shop, .factory] {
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
                    - Space.m - setting.prompt
                let over = CGRect(
                    x: 0, y: dock - Space.xxl, width: setting.screen.width, height: Space.xxl)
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
        for scene in [Scene.projects, .csvExport, .factory] {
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
                #expect(!drawn.has(.accentFill, setting.scheme), "no Waiting mark until it's known")
                let hint = try await stage.heard().first { $0.role == "AXTextField" }
                #expect(hint?.label == "Ask the lead, or another bot with @")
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
            [{"id": "lead", "name": "Travis", "description": "Plans the work and writes the cards",
              "status": "idle", "run": null, "notes": 0},
             {"id": "developer", "name": "developer", "description": "Builds what the cards say",
              "status": "idle", "run": null, "notes": 0}]
            """,
            .projectList: project, .runList: "[]", .approvalList: "[]", .routineList: Self.noRoutines,
            .boardShow: Self.noCards, .channelHistory: "[]",
        ])
        let session = try await Demo(link: link).session
        for (scene, name, says) in [
            (Scene.shop, "project-empty",
             ["The web shop. Opens its instructions.", "Chat",
              "No cards yet. Tell Travis what you want built."]),
            (.factory, "factory-empty",
             ["Factory", "Nothing is going on. Tell Travis what you want built.", "Routines, 0"]),
            // It's never empty: only the main project, and none that's quiet.
            (.projects, "projects-one", ["Projects", "shop, The web shop"]),
        ] {
            for setting in Setting.drawn {
                let stage = try await stage(scene, session, setting)
                let heard = try await stage.heard().filter { $0.role != "AXTabGroup" }
                #expect(heard.prefix(says.count).map(\.label) == says, "\(scene), \(setting.name)")
                #expect(!heard.contains { $0.label.contains("quiet") }, "no line for none")
                let drawn = try stage.picture()
                #expect(!drawn.has(.accentFill, setting.scheme), "nothing waits")
                expectOneLine(drawn, setting, scene)
                try drawn.keep("\(name)-\(setting.name)")
            }
        }
    }

    @Test func theMiddleOfTheFactoryTabGoesOnToTheBots() async throws {
        let session = try await Demo().session
        for setting in [Setting.dark, .light] {
            let stage = try await stage(.factory, session, setting)
            // As far as its mockup is.
            try await stage.scroll(by: 590)
            let heads = try await stage.heard()
                .filter { $0.role == "AXHeading" && $0.frame.minY > Stage.bar }
            #expect(heads.map(\.label) == ["Done lately", "Bots"])
            try stage.picture().keep("factory-middle-\(setting.name)")
        }
    }

    /// Nobody would get what's written.
    @Test func aFactoryWithoutBotsHasNoPrompt() async throws {
        let link = StagedLink(answers: [.botList: "[]", .runList: "[]"])
        let session = try await Demo(link: link).session
        for scene in Scene.all {
            let stage = try await stage(scene, session, .dark)
            #expect(try !stage.picture().has(.field, .dark), "\(scene)")
            #expect(try await !stage.heard().contains { $0.label == "Bots" }, "no label over nothing")
        }
    }

    @Test func aFailedReadStandsOverWhatWasThere() async throws {
        let link = StagedLink()
        let demo = try await Demo(project: "csv-export", link: link)
        let words = "the factory acme is being loaded again; try in a moment"
        demo.store.show([.chat(.lead)])
        await demo.session.settled()
        for method in [StagedLink.Method.projectList, .boardShow, .runList, .channelHistory] {
            link.refuse(method, words)
        }
        demo.store.retry([.projects, .board(project: "csv-export"), .runs, .chat(.lead)])
        await demo.session.settled()
        for (scene, stays) in [
            (Scene.lead, "4 wait for you"), (.projects, "shop, 2 cards left"),
            (.csvExport, "#61 Export endpoint GET /orders.csv, developer, asks you"),
            (.factory, "#62 Export button, designer, asks you, 24 min"),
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
                    x: Space.margin, y: said.frame.minY, width: Measures(setting.size).lead,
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
        let session = try await Demo(project: "csv-export", link: link).session
        link.lose(why)
        try await until { session.reach != nil }
        for scene in why == .macAway ? Scene.all : [.projects] {
            for setting in Setting.all {
                let stage = try await stage(scene, session, setting)
                let head = try #require(session.reach).head
                let heard = try await stage.heard()
                // A chat goes on over what's in view.
                let first = heard.first { $0.frame.minY >= Stage.bar }
                #expect(first?.label.hasPrefix(head) == true, "\(scene)")
                let drawn = try stage.picture()
                expectOneLine(drawn, setting, scene)
                let state = why == .macAway ? "mac-away" : "\(why)"
                try drawn.keep("\(scene.name)-\(state)-\(setting.name)")
            }
        }
    }

    @Test func aLongProjectEndsWithShowAll() async throws {
        let card = { (number: Int, column: String, title: String, bot: String, more: String) in
            """
            {"number": \(number), "column": "\(column)", "place": null,
             "title": "\(title)", "priority": "normal", "assignee": {"bot": "\(bot)"},
             "updated_at_ms": \(number), "waits_for": [], "run": null\(more)}
            """
        }
        let done = (34...70).map { number in
            let isLong = number == 70
            let title =
                isLong
                ? "Refunds over the limit need a second approval from someone in finance before they go out"
                : "Export button"
            return card(number, "done", title, isLong ? "developer" : "designer", "")
        }
        let columns = ["backlog", "in_progress", "review", "done"].map {
            "{\"column\": \"\($0)\", \"starts\": []}"
        }
        let going = [card(72, "in_progress", "Invoice PDF", "designer", "")]
        let later = (101...123).map { card($0, "backlog", "Later", "qa", "") }
        let link = StagedLink(answers: [
            .boardShow: """
            {"columns": [\(columns.joined(separator: ","))],
             "cards": [\((later + going + done).joined(separator: ","))]}
            """
        ])
        let session = try await Demo(link: link).session
        for setting in Setting.all {
            let stage = try await stage(.shop, session, setting)
            let top = try await stage.heard().map(\.label)
            try stage.picture().keep("project-long-\(setting.name)")
            if setting.size == .large {
                #expect(top.contains("Backlog 23") && top.contains("Show all 23"))
                #expect(top.count { $0.hasSuffix(" Later, qa") } == 5)
            }
            try await stage.scroll()
            let heard = try await stage.heard()
            #expect(heard.contains { $0.label == "Show all 37" })
            try stage.picture().keep("project-long-end-\(setting.name)")
        }
    }

    /// It can be deleted on the Mac while its page is open.
    @Test func aProjectThatsGoneSaysSo() async throws {
        let demo = try await Demo()
        for setting in Setting.all {
            let stage = try await stage(.project("refunds"), demo.session, setting)
            let heard = try await stage.heard()
            #expect(heard.first?.label == "refunds isn't there any more.")
            #expect(!heard.contains { $0.label == "Chat" || $0.label == "Try again" })
            try stage.picture().keep("project-gone-\(setting.name)")
        }
    }

    /// At the accessibility sizes the instructions are behind a word, and
    /// what was said keeps three lines.
    @Test func aProjectsHeadLeavesRoomForItsCards() async throws {
        let link = StagedLink(answers: [
            .channelHistory: """
            [{"seq": 1, "id": "m", "channel": "shop", "ts_ms": 1, "author": "you", "author_kind": "you", "approval": null,
              "text": "\(String(repeating: "Long words of yours ", count: 40))"}]
            """
        ])
        let session = try await Demo(project: "csv-export", link: link).session
        for setting in Setting.drawn {
            let heard = try await stage(.csvExport, session, setting).heard()
            let measures = Measures(setting.size)
            let isLarge = setting.size.isAccessibilitySize
            let (about, chat) = (heard[0], heard[1])
            #expect(about.label.hasSuffix("Opens its instructions."))
            // Right under the bar, and `space-s` over the chat.
            #expect(about.frame.minY == setting.head + Stage.bar - Stage.statusBar, "\(setting.name)")
            #expect(chat.frame.minY - about.frame.maxY == Space.s, "\(setting.name)")
            #expect(about.frame.height == max(Space.tap, (isLarge ? 1 : 2) * measures.subheadline.line))
            let second = chat.frame.height - 2 * Space.m - measures.line - Space.xs
            let lines = second / measures.subheadline.line
            // A Mac's lines are a little off a phone's.
            #expect(lines.rounded() == (isLarge ? 3 : 1), "\(setting.name): \(lines)")
        }
    }

    @Test func aProjectsInstructionsAreShownWhole() async throws {
        let demo = try await Demo(project: "csv-export")
        let project = try #require(demo.store.project("csv-export"))
        for setting in Setting.drawn {
            let about = ScrollView {
                About(project: project, leader: demo.store.leader).padding(Space.margin)
            }
            let stage = try await Stage(about, of: demo.session, setting, at(.projects), at: .quiet)
            let heard = try await stage.heard()
            #expect(
                heard.map(\.label) == [
                    "Customers can export their orders as CSV, so that their bookkeeping opens them "
                        + "without work by hand.",
                    "Semicolons, not commas.", "bots, Travis, developer, designer, qa",
                    "in, the folder shop on your Mac",
                    "These are the project's instructions: every bot follows them here. "
                        + "Ask Travis to change them.",
                ])
            try stage.picture().keep("project-about-\(setting.name)")
        }
    }

    /// In the tabs' greys and not in the lead's own color, with the dot only
    /// while another tab is in front.
    @Test func theLeadsTabIsItsSpark() async throws {
        let tab = CGRect(x: 89, y: 796, width: 43, height: 44)
        let dot = CGRect(x: 135, y: 806, width: 4, height: 4)
        for (scene, mark, ground) in [
            (Scene.projects, Paint.muted, Paint.canvas), (.lead, .text, .raised),
        ] {
            let demo = try await Demo()
            let quiet = try await stage(scene, demo.session, .dark).picture()
            #expect(quiet.has(mark, in: tab) && !quiet.has(.botSky, in: tab))
            #expect(quiet.isOnly(ground, in: dot))
            let event = EventRecord(
                seq: 9_000, factory: "acme", kind: "message.posted", subject: "channel:@lead")
            demo.store.take(event, isShown: true)
            let new = try await stage(scene, demo.session, .dark).picture()
            #expect(new.isOnly(scene == .lead ? ground : .text, in: dot), "\(scene)")
            if scene == .projects { try new.keep("projects-new") }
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

    /// Between the bar's buttons, over the prompt's edge, and beside and
    /// under the dock.
    @Test func nothingShowsThroughAtTheEdges() async throws {
        let session = try await Demo().session
        for isSolid in [false, true] {
            for by in stride(from: CGFloat(20), to: 100, by: 11) {
                let stage = try await stage(.factory, session, .dark.with { $0.isSolid = isSolid })
                try await stage.scroll(by: by)
                let drawn = try stage.picture()
                if by == 53 { try drawn.keep("factory-scrolled\(isSolid ? "-solid" : "")") }
                for area in [
                    CGRect(x: 130, y: 0, width: 180, height: Stage.bar),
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

    /// A project's first line stands right under the bar, where the fade is
    /// once the list has moved. At rest it has its whole color from its
    /// capitals down.
    @Test func atRestTheFirstLineHasItsWholeColor() async throws {
        let session = try await Demo(project: "csv-export").session
        for setting in Setting.drawn {
            let drawn = try await stage(.csvExport, session, setting).picture()
            // The upper half of the line, with its capitals' tops.
            let line = Measures(setting.size).subheadline.line
            let top = CGRect(
                x: Space.margin, y: setting.head + Stage.bar - Stage.statusBar,
                width: setting.screen.width / 2, height: line / 2)
            let whole = try await stage(.csvExport, session, setting.with { $0.isSolid = true })
                .picture()
            // At the accessibility sizes it's the word "About".
            let paint = setting.size.isAccessibilitySize ? Paint.text : .muted
            #expect(drawn.has(paint, in: top, setting.scheme), "\(setting.name)")
            #expect(drawn.looksLike(whole, in: top), "\(setting.name): dimmed")
        }
    }

    /// From `space-l` on the fade is whole: no line reaches the bar's lower
    /// edge in its own color, and without the fade some do.
    @Test func aLineThatScrollsAwayIsGoneByTheBar() async throws {
        let session = try await Demo().session
        let edge = CGRect(x: 0, y: Stage.bar, width: Setting.dark.screen.width, height: Space.xs)
        for by in [Space.l, Space.l + 60] {
            let stage = try await stage(.factory, session, .dark)
            try await stage.scroll(by: by)
            let solid = try await self.stage(.factory, session, .dark.with { $0.isSolid = true })
            try await solid.scroll(by: by)
            let (drawn, whole) = (try stage.picture(), try solid.picture())
            let there = [Paint.text, .muted].filter { whole.has($0, in: edge) }
            #expect(there != [], "no line is at the edge, scrolled \(by)")
            for paint in there {
                #expect(!drawn.has(paint, in: edge), "\(paint), scrolled \(by)")
            }
        }
    }

    @Test func thePromptAndTheTabsMeasureWhatIsDrawn() async throws {
        let session = try await Demo().session
        let drawn = try await stage(.projects, session, .dark).picture()
        // 34 of safe foot, tabs of 44, 12, and a prompt of 56.
        #expect(drawn.isOnly(.field, in: CGRect(x: 65, y: 730, width: 8, height: 52)))
        #expect(drawn.isOnly(.raised, in: CGRect(x: 26.5, y: 755, width: 5, height: 2)))
        #expect(drawn.isOnly(.field, in: CGRect(x: 18, y: 755, width: 7, height: 2)))
        // The capsule of Projects: 64 wide in the middle, 16 from its neighbors.
        #expect(drawn.isOnly(.raised, in: CGRect(x: 170, y: 817, width: 12, height: 2)))
        #expect(drawn.isOnly(.raised, in: CGRect(x: 195, y: 797, width: 12, height: 3)))
        #expect(drawn.isOnly(.canvas, in: CGRect(x: 154, y: 797, width: 14, height: 42)))
        // Without a home indicator the tabs stand 8 over the edge.
        let without = try await stage(.projects, session, .dark.with { $0.foot = 0 }).picture()
        #expect(without.isOnly(.raised, in: CGRect(x: 195, y: 823, width: 12, height: 3)))
        #expect(without.isOnly(.canvas, in: CGRect(x: 0, y: 867, width: 402, height: 7)))
    }

    @Test func writingTakesTheTabsAwayAndThePromptGrowsToSixLines() async throws {
        // Without the line over the prompt, which has its own test.
        let link = StagedLink()
        link.refuse(.channelPreview, "not now")
        let session = try await Demo(link: link).session
        let texts = [
            ("writing", "@developer the CSV export needs a header row, so that"),
            ("writing-long", String(repeating: "one line of words and more\n", count: 12)),
        ]
        for (name, text) in texts {
            for setting in Setting.all.map({ $0.with { $0.foot = Setting.keyboard } }) {
                let whereabouts = at(.projects)
                whereabouts.draft = text
                let stage = try await Stage(
                    FirstScreen(session: session, tab: .projects), of: session, setting, whereabouts)
                try await stage.write()
                let heard = try await stage.heard()
                #expect(!heard.contains { $0.role == "AXTabGroup" }, "\(setting.name)")
                let drawn = try stage.picture()
                try drawn.keep("projects-\(name)-\(setting.name)")
                let foot = setting.screen.height - Setting.keyboard
                let under = CGRect(x: 0, y: foot - 7, width: setting.screen.width, height: 6)
                #expect(drawn.isOnly(.canvas, in: under, setting.scheme), "8 over the keyboard")
                // Its top stays 8 under the bar, however much is written.
                let over = CGRect(x: 130, y: Stage.bar, width: 100, height: 7)
                #expect(drawn.isOnly(.canvas, in: over, setting.scheme) || name == "writing")
                // At the largest text that leaves less than a line of the
                // list, which would only be scraps.
                if name == "writing-long", setting.size != .large {
                    let free = CGRect(
                        x: 0, y: Stage.bar, width: setting.screen.width, height: Self.leftFree)
                    #expect(drawn.isOnly(.canvas, in: free, setting.scheme))
                }
            }
        }
    }

    /// What failed here now and then: another test held the main thread, and
    /// the prompt was still on its way when the picture was taken.
    @Test func aPictureWaitsForThePromptHoweverLateItMoves() async throws {
        // Without the line over the prompt, which has its own test.
        let link = StagedLink()
        link.refuse(.channelPreview, "not now")
        let session = try await Demo(link: link).session
        let setting = Setting.largest.with { $0.foot = Setting.keyboard }
        let whereabouts = at(.projects)
        whereabouts.draft = String(repeating: "one line of words and more\n", count: 12)
        let stage = try await Stage(
            FirstScreen(session: session, tab: .projects), of: session, setting, whereabouts)
        Task { @MainActor in
            let end = ContinuousClock.now + .milliseconds(900)
            while ContinuousClock.now < end {}
        }
        try await stage.write()
        let free = CGRect(x: 0, y: Stage.bar, width: setting.screen.width, height: Self.leftFree)
        #expect(try stage.picture().isOnly(.canvas, in: free))
    }

    /// A line of the list that would only show in the two fades is no line:
    /// between the bar and a full prompt it's canvas then.
    @Test func aFullPromptLeavesNoScrapsOfTheList() async throws {
        let link = StagedLink()
        link.refuse(.channelPreview, "not now")
        let session = try await Demo(link: link).session
        let wide = Setting.dark.with { $0.foot = Setting.keyboard }
        for isAway in [false, true] {
            if isAway {
                link.lose(.macAway)
                try await until { session.reach != nil }
            }
            // The reach line, pinned at this size, takes its part of the room.
            let setting = wide.with {
                $0.name = isAway ? "xxxl-away" : "ax3-402"
                $0.size = isAway ? .xxxLarge : .accessibility3
                if isAway { $0.screen = CGSize(width: 393, height: 852) }
            }
            let whereabouts = at(.projects)
            whereabouts.draft = String(repeating: "one line of words\n", count: 12)
            let stage = try await Stage(
                FirstScreen(session: session, tab: .projects), of: session, setting, whereabouts)
            try await stage.write()
            let drawn = try stage.picture()
            try drawn.keep("projects-full-\(setting.name)")
            let line = Measures(setting.size).line
            let prompt = 6 * line + 2 * Fixed.promptWords + Fixed.prompt - Space.tap
                + (setting.size.isAccessibilitySize ? Space.tap : 0)
            let dock = setting.screen.height - Setting.keyboard - Space.s - prompt
            var top = Stage.bar
            if isAway {
                let head = try #require(session.reach).head
                let said = try await stage.heard().first { $0.label.hasPrefix(head) }
                top = try #require(said).frame.maxY
            }
            #expect(dock - top > line, "\(setting.name): the old rule would show the list")
            #expect(dock - top < line + Space.l + Space.xxl, "\(setting.name)")
            let free = CGRect(x: 0, y: top, width: setting.screen.width, height: dock - top - 1)
            #expect(drawn.isOnly(.canvas, in: free, setting.scheme), "\(setting.name)")
        }
    }

    /// At the accessibility sizes a draft you aren't writing takes two lines
    /// at most, so the list stays. At the others it keeps its height.
    @Test func aDraftAtRestLeavesTheListInReach() async throws {
        let session = try await Demo().session
        let narrow = Setting.largest.with {
            $0.name = "375-ax5"
            $0.size = .accessibility5
            $0.screen = CGSize(width: 375, height: 667)
            $0.foot = 0
        }
        let long = (1...8).map { "row \($0)" }.joined(separator: "\n") + " End"
        // From its first row to its last, as the words stand at its side.
        let height = { (drawn: Drawn, setting: Setting) in
            let rows = try #require(drawn.rows(of: .field, setting.scheme))
            return rows.upperBound - rows.lowerBound + 1 / CGFloat(Drawn.scale) + 2 * Space.hair
        }
        for (draft, atRest, grown) in [("row", 1, 1), ("row\nrow", 2, 2), (long, 2, 6)] {
            for setting in [Setting.dark, .largest, narrow] {
                let isLarge = setting.size.isAccessibilitySize
                let line = Measures(setting.size).line
                let whereabouts = at(.projects)
                whereabouts.draft = draft
                let stage = try await Stage(
                    FirstScreen(session: session, tab: .projects), of: session, setting, whereabouts)
                let drawn = try stage.picture()
                try drawn.keep("projects-rest-\(grown)-\(setting.name)")
                let lines = CGFloat(isLarge ? atRest : grown)
                let high = setting.prompt + (lines - 1) * line + (isLarge ? Space.tap : 0)
                let measured = try height(drawn, setting)
                // A Mac's line of Body is up to 2 lower than a phone's.
                #expect(abs(measured - high) <= 2 * lines, "\(setting.name), \(grown): \(measured), \(high)")
                let list = CGRect(x: 0, y: Stage.bar, width: setting.screen.width, height: 100)
                #expect(!drawn.isOnly(.canvas, in: list, setting.scheme), "the list shows")
                if isLarge, atRest == 2 {
                    let top = try #require(drawn.rows(of: .field, setting.scheme)).lowerBound
                    let second = CGRect(
                        x: 2 * Space.l, y: top + Fixed.promptWords + line + Space.s,
                        width: setting.screen.width / 2, height: line - Space.s)
                    #expect(!drawn.isOnly(.field, in: second, setting.scheme), "the second line")
                }
                let heard = try await stage.heard()
                #expect(heard.contains { $0.value == draft }, "VoiceOver reads all of it")
                #expect(!heard.contains { $0.label == draft }, "and once")

                try await stage.write()
                #expect(whereabouts.draft == draft)
                if grown == 6, isLarge {
                    let written = try height(stage.picture(), setting)
                    #expect(written > measured + line, "\(setting.name)")
                }
            }
        }
    }

    /// The field under them can be a little lower than the words' own lines,
    /// and that mustn't cost them the second.
    @Test(arguments: DynamicTypeSize.allCases.filter(\.isAccessibilitySize))
    func theWordsAtRestKeepTheirSecondLine(size: DynamicTypeSize) throws {
        let line = Measures(size).line
        let draw = { (draft: String, limit: Int, short: CGFloat) in
            let words = Resting(draft: draft, lines: limit)
                .frame(width: 300, height: 2 * line - short)
                .frame(height: 4 * line, alignment: .top)
                .background(Paint.field)
                .environment(\.dynamicTypeSize, size)
                .environment(\.colorScheme, .dark)
            let renderer = ImageRenderer(content: words)
            renderer.scale = CGFloat(Drawn.scale)
            return try Drawn(#require(renderer.cgImage))
        }
        let two = "row\nrow"
        let more = two + "\nrow"
        for draft in [two, more] {
            // With room to spare.
            let whole = try draw(draft, 2, -line)
            let rows = try #require(whole.rows(of: .text, .dark))
            #expect(rows.upperBound - rows.lowerBound > line, "both lines")
            for short: CGFloat in [0, 0.5, 2, 4] {
                let drawn = try draw(draft, 2, short)
                #expect(drawn.looksLike(whole), "\(draft.debugDescription), \(short) short")
            }
        }
        let uncut = try draw(two, 6, -line)
        #expect(try draw(two, 2, 0).looksLike(uncut), "no … when nothing follows")
        #expect(try !draw(more, 2, 0).looksLike(uncut), "… when more follows")
    }

    /// At every width with room for it, a mark stands on the line its state
    /// begins on, and "asks you" is on that line whole.
    @Test(arguments: [DynamicTypeSize.accessibility3, .accessibility5])
    func aMarkNeverPartsFromItsWord(size: DynamicTypeSize) throws {
        let line = Measures(size).subheadline.line
        // The room beside the lead of a row, on the narrowest phone.
        let narrowest = 375 - 2 * Space.margin - Measures(size).lead - Space.m
        let states: [(WaitReason, Paint, Bool)] = [
            (.permission, .accentFill, true), (.start, .badSoft, false),
        ]
        for (reason, paint, isWhole) in states {
            let standing = Standing.of(run: .known(.waiting), waits: .known(reason))
            for bot in ["ops", "designer"] {
                for width in stride(from: narrowest, through: 640, by: 5) {
                    let words = SecondLineView(line: SecondLine(.words(bot), .status(standing)))
                        .frame(width: width, alignment: .leading)
                        .background(Paint.canvas)
                        .environment(\.dynamicTypeSize, size)
                        .environment(\.colorScheme, .dark)
                    let renderer = ImageRenderer(content: words)
                    renderer.scale = CGFloat(Drawn.scale)
                    let drawn = try Drawn(#require(renderer.cgImage))
                    // Only the state's word is `text` here.
                    let mark = try #require(drawn.rows(of: paint, .dark))
                    let word = try #require(drawn.rows(of: .text, .dark))
                    let middle = (mark.lowerBound + mark.upperBound) / 2
                    #expect(
                        word.lowerBound < middle && middle - word.lowerBound < line,
                        "\(standing.word) after \(bot), \(width) wide")
                    #expect(
                        !isWhole || word.upperBound - word.lowerBound < line,
                        "\(standing.word) after \(bot), \(width) wide")
                }
            }
        }
    }

    /// The middle of a mark is the middle of the small letters beside it. A
    /// mark was drawn about a point too low.
    @Test(arguments: [DynamicTypeSize.large, .xxxLarge, .accessibility3, .accessibility5])
    func aMarkStandsInTheMiddleOfTheSmallLetters(size: DynamicTypeSize) throws {
        for (mark, tone, paints) in [
            (Standing.Mark.asks, Standing.Tone.accent, (Paint.accentFill, Paint.text)),
            (.goes, .good, (.good, .muted)), (.stopped, .bad, (.bad, .text)),
            (.failed, .bad, (.badSoft, .text)),
        ] {
            let words = SecondLineView(line: SecondLine(.status(Standing(mark, "zzz", tone))))
                .fixedSize()
                .padding(Space.s)
                .background(Paint.canvas)
                .environment(\.dynamicTypeSize, size)
                .environment(\.colorScheme, .dark)
            let renderer = ImageRenderer(content: words)
            renderer.scale = CGFloat(Drawn.scale)
            let drawn = try Drawn(#require(renderer.cgImage))
            let middle = { (paint: Paint) in
                let rows = try #require(drawn.rows(of: paint, .dark))
                return (rows.lowerBound + rows.upperBound) / 2
            }
            let off = try middle(paints.0) - middle(paints.1)
            #expect(abs(off) <= 0.5, "\(mark) at \(size): \(off) too low")
        }
    }

    /// The day's numbers end its name's line, where the rows over it have
    /// their count, and the meter under both is as wide as the row. They
    /// stood beside the two, halfway down, on a line no other row has.
    @Test func theDaysTokensEndTheirNamesLine() throws {
        let width: CGFloat = 362
        let row = TokensRow(words: "412k of 2M", share: 0.2)
            .frame(width: width)
            .background(Paint.canvas)
            .environment(\.dynamicTypeSize, .large)
            .environment(\.colorScheme, .dark)
        let renderer = ImageRenderer(content: row)
        renderer.scale = CGFloat(Drawn.scale)
        let drawn = try Drawn(#require(renderer.cgImage))
        let line = Measures(.large).line
        let end = CGRect(x: width - Space.xxl, y: Space.m, width: Space.xxl, height: line)
        #expect(drawn.has(.muted, in: end), "the numbers, at the end of the first line")
        #expect(drawn.has(.text, in: CGRect(x: 0, y: Space.m, width: Space.xxl, height: line)))
        #expect(
            !drawn.has(.muted, in: CGRect(x: width - Space.xxl, y: Space.m + line, width: Space.xxl, height: 3)),
            "and not lower than it")
        // Under the line, the meter reaches the row's end.
        let top = Space.m + line + Space.s
        let under = CGRect(x: width - Space.l, y: top + 2, width: Space.s, height: Fixed.meter - 4)
        #expect(drawn.isOnly(.raised, in: under))
    }

    /// At the largest text a count goes under a row's words. An unread dot
    /// says nothing on a line of its own: it stays at the end of the first.
    @Test func anUnreadDotStaysOnTheFirstLineAtTheLargestText() async throws {
        let session = try await Demo(project: nil).session
        let stage = try await stage(.projects, session, .largest)
        let row = try #require(
            try await stage.heard().first { $0.label.hasSuffix("3 cards left, new messages") })
        let drawn = try stage.picture()
        let line = Measures(.accessibility3).line
        let dot = CGRect(
            x: row.frame.maxX - Fixed.unread, y: row.frame.minY + Space.m, width: Fixed.unread,
            height: line)
        #expect(drawn.has(.text, in: dot))
    }

    /// What a prompt of six lines leaves under the bar at the largest text
    /// drawn here, less what its own edge takes: a line of the app's face is
    /// a point higher on a Mac than one of the system's was.
    private static let leftFree: CGFloat = 28

    private static let noCards = """
        {"columns": [{"column": "backlog", "starts": []}], "cards": []}
        """
    private static let noRoutines = """
        {"host": null, "here": true, "this_mac": "m", "paused_at_ms": null, "routines": []}
        """

    // MARK: Drawing

    /// An empty prompt has the height of one line, whatever was drawn before.
    private func expectOneLine(_ drawn: Drawn, _ setting: Setting, _ scene: Scene) {
        let high = drawn.promptHeight(setting.scheme)
        #expect(high == setting.prompt, "\(scene), \(setting.name)")
    }

    private func at(_ tab: Tabs) -> Whereabouts {
        let whereabouts = Whereabouts()
        if tab != whereabouts.tab { whereabouts.tap(tab) }
        return whereabouts
    }

    private func stage(_ scene: Scene, _ session: Session, _ setting: Setting) async throws -> Stage {
        if let place = scene.place {
            return try await Stage(
                PushedScreen(session: session, place: place, tab: scene.tab), of: session, setting,
                at(scene.tab), at: place)
        }
        return try await Stage(
            FirstScreen(session: session, tab: scene.tab), of: session, setting, at(scene.tab))
    }
}
