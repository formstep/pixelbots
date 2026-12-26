import Foundation
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI
@testable import ForgeWire

/// A second line as it's drawn, its marks by name.
private func drawn(_ line: SecondLine?) -> String? {
    line?.parts.map { part in
        switch part {
        case .words(let words): words
        case .status(let standing):
            (standing.mark.map { Symbol($0).rawValue + " " } ?? "") + standing.word
        }
    }
    .joined(separator: " · ")
}

/// What stands before a row: a spark by its character, a symbol by its name.
private func drawn(_ lead: Lead) -> String {
    switch lead {
    case .spark(let spark):
        "\(spark.shown(at: .now, isStill: true))" + (spark.works ? " working" : "")
    case .project: "#"
    case .symbol(let symbol, let paint): "\(symbol.rawValue) \(paint.rawValue)"
    case .none: ""
    }
}

@MainActor
@Suite struct MadeUpFactory {
    @Test func theProjectsReadAsInTheMockup() async throws {
        let demo = try await Demo()
        let (seen, store) = (demo.seen(), demo.store)
        let lead = LeadTab(store)
        #expect(lead.name == "Travis" && lead.look?.center == "✹" && !lead.isNew)
        #expect(store.waiting == 4)
        #expect(
            store.busyProjects.map { drawn(seen.second(of: $0)) } == [
                "2 cards left", "tray asks you · 3 cards left",
                "Find an order by its customer",
            ])
        #expect(["shop", "csv-export", "order-search"].map(store.hasNews) == [false, true, false])
        #expect(
            store.quietProjects.map { "\($0.name): \(drawn(seen.second(ofQuiet: $0)) ?? "")" } == [
                "csv-import: 18 December · Shops bring their orders from another system",
                "checkout-retry: 14 December · A payment that failed is tried again",
                "new-shop-page: 9 December · The first page a customer sees",
                "invoice-pdf: 2 December · Every order gets an invoice",
            ])
    }

    @Test func theBotsReadAsInTheMockup() async throws {
        let demo = try await Demo()
        let bots = try #require(demo.store.bots.value)
        #expect(
            bots.map { demo.store.leader.shown($0.id) }
                == ["Travis", "developer", "designer", "reviewer", "qa", "ops"])
        #expect(
            bots.map { drawn(demo.seen().lead(of: $0)) }
                == ["✹", "✢", "❋", "✽", "✺", "✷ working"])
        #expect(
            bots.map { drawn(demo.seen().second(of: $0)) } == [
                "Plans the work and writes the cards",
                "tray asks you · to run a command",
                "tray asks you · which mock to build for #62",
                "Reads every change before it lands",
                "Tests what the others built",
                "circle-fill working · 2 min",
            ])
    }

    @Test func aProjectReadsAsInTheMockup() async throws {
        let demo = try await Demo(project: "csv-export")
        #expect(!demo.store.asks(in: "csv-export"), "its cards ask, and not its chat")
        #expect(drawn(demo.seen().second(ofChat: "csv-export"))
                == "Travis: I put it on #61. #62 and #63 aren't touched by it.")
        let board = try #require(demo.store[board: "csv-export"].value)
        let columns = BoardList(board).columns
        #expect(columns.map(\.name) == ["Backlog", "Ready", "In progress", "Review", "Done"])
        #expect(columns.map { $0.cards.map(\.number) } == [[], [63], [61, 62], [], [58]])
        let cards = columns.flatMap(\.cards)
        #expect(cards.map { drawn(demo.seen().lead(of: $0)) } == ["✢", "✢", "❋", "✢"])
        #expect(
            cards.map { drawn(demo.seen().second(of: $0)) } == [
                "developer · waits for #61", "developer · tray asks you",
                "designer · tray asks you", "developer",
            ])
        let project = try #require(demo.store.project("csv-export"))
        let about = About(project: project, leader: demo.store.leader)
        #expect(
            about.facts.map { "\($0.name): \($0.value)" } == [
                "bots: Travis, developer, designer, qa", "in: the folder shop on your Mac",
            ])
    }

    @Test func theMainProjectReadsAsOnTheMac() async throws {
        let demo = try await Demo()
        #expect(
            drawn(demo.seen().second(ofChat: "shop"))
                == "developer: The retry waits 2, 10 and 60 seconds now, and gives up after the third.")
        let columns = BoardList(try #require(demo.store[board: "shop"].value)).columns
        #expect(columns.map { $0.cards.map(\.number) } == [[64, 65], [66], [], [59], []])
        let cards = columns.flatMap(\.cards)
        #expect(
            cards.map { drawn(demo.seen().lead(of: $0)) }
                == ["✹", "circle-dashed muted", "circle-dashed muted", "✢"])
        #expect(
            cards.map { drawn(demo.seen().second(of: $0)) }
                == ["Travis", "no bot yet", "no bot yet", "developer"])
    }

    @Test func theFactorysPageReadsAsInTheMockup() async throws {
        let demo = try await Demo()
        let lines = { (isAway: Bool) in
            let seen = demo.seen(isAway: isAway)
            let overview = Overview(
                runs: demo.store.runs.value ?? [], routines: demo.store.routines.value,
                usage: demo.store.usage.value, at: seen.moment)
            return overview.groups.flatMap { group in
                [group.kind.rawValue]
                    + group.lines.map { line in
                        let told = seen.told(line)
                        return [drawn(told.lead), told.name, drawn(told.second)]
                            .compactMap(\.self).joined(separator: " | ")
                    }
            }
        }
        #expect(
            lines(false) == [
                "Needs a look",
                "warning-circle bad-soft | qa failed: playwright exited 1 | Check the export in Safari · yesterday 16:02",
                "warning-circle bad-soft | heal-incident is off after failing",
                "Now",
                "❋ | #62 Export button | designer · tray asks you · 24 min",
                "✢ | #61 Export endpoint GET /orders.csv | developer · tray asks you · 13 min",
                "✷ working | The docs site shows a 404 on /export. Find out why. | ops · circle-fill working · 2 min",
                "Next",
                "✹ | board-summary | Travis · 17:45",
                "✺ | nightly-e2e | qa · tomorrow 02:00",
                "Done lately",
                "✹ | The board has 2 cards in progress and nothing blocked. | Travis · board-summary · yesterday 17:45",
                "✢ | Paginated GET /orders, with 3 tests. | developer · yesterday 15:20",
            ])
        #expect(lines(true)[4] == "❋ | #62 Export button | designer · tray asks you")
        let usage = try #require(demo.store.usage.value)
        #expect(TokensToday(usage).words == "412k of 2M")
    }

    @Test func theMenuSaysWhatWaitsAndWhatsWrong() async throws {
        let demo = try await Demo()
        let factories = try #require(demo.session.factories.value)
        let under = factories.map {
            FactoryMenu.under($0, waiting: demo.session.stores[$0.id]?.waiting ?? 0)
        }
        #expect(
            under == ["4 wait for you", "1 waits for you", "not loaded: forge.toml is missing"])
        #expect(FactoryMenu.under(factories[0], waiting: 0) == nil)
        #expect(demo.session.waitsElsewhere)
    }

    @Test func theOtherFactoryIsWhole() async throws {
        let demo = try await Demo(factory: "notes-app")
        #expect(demo.store.waiting == 1)
        let writer = try #require(demo.store.bots.value?.first)
        #expect(drawn(demo.seen().second(of: writer)) == "tray asks you · to go on")
        #expect(demo.store.leader == .nobody, "it has no lead")
        #expect(LeadTab(demo.store) == LeadTab(name: "#all"), "two bubbles, and no spark")
        #expect(demo.seen().second(ofChat: "notes-app") == nil, "nothing was said yet")
        #expect(
            demo.store.projects.value.map { $0.map { demo.seen().second(of: $0) } } == [nil],
            "no cards, no instructions, nothing that asks: one line")
    }
}

/// What a row says of states the made-up factory isn't in.
@MainActor
@Suite struct OtherStates {
    /// What asks on a card of it, or in another chat, isn't said on the row
    /// of its own.
    @Test func aProjectsChatSaysWhatAsksInIt() async throws {
        for (channel, isIts) in [
            (#""shop""#, true), (#""all""#, false), (#""@lead""#, false), ("null", false),
            (#""csv-export""#, false), ("\"#59\"", false),
        ] {
            let link = StagedLink(answers: [
                .approvalList: """
                [{"id": 1, "status": "pending", "run": 9, "requested_by": "qa",
                  "channel": \(channel), "ask": {"kind": "budget"}, "created_at_ms": 0}]
                """,
                .channelHistory: """
                [{"seq": 1, "id": "m", "channel": "shop", "ts_ms": 1, "author": "you", "author_kind": "you", "text": "Go on.", "approval": null}]
                """,
            ])
            let demo = try await Demo(link: link)
            let said = drawn(demo.seen().second(ofChat: "shop"))
            #expect(said == (isIts ? "tray asks you" : "You: Go on."), "\(channel)")
        }
    }

    @Test func aProjectSaysOnlyWhatThereIs() async throws {
        let demo = try await Demo()
        var project = try #require(demo.store.projects.value?.last)
        let says = { drawn(demo.seen().second(of: project)) }
        (project.waits, project.open) = (true, 1)
        #expect(says() == "tray asks you · 1 card left")
        project.open = 0
        #expect(says() == "tray asks you", "and not what it's about")
        project.waits = false
        #expect(
            says() == "Customers can export their orders as CSV, so that their bookkeeping opens "
                + "them without work by hand.")
        project.about = " \n"
        #expect(says() == nil)
        #expect(drawn(demo.seen().second(ofQuiet: project)) == "24 December")
    }

    /// apps/ios/DESIGN.md, "Bars and materials": what stands in the middle.
    @Test func aPushedScreensBarSaysWhatItIs() async throws {
        let store = try await Demo().store
        let title = { (place: Place) in BarTitle(place) }
        guard case .lead(let spark, "Travis") = BarTitle(.lead, in: store) else {
            Issue.record("the lead's spark and name")
            return
        }
        #expect(spark.look?.center == "✹")
        #expect(BarTitle(.projects, in: store) == nil, "its page says its name")
        #expect(BarTitle(.factory, in: store) == nil)
        #expect(title(.project("csv-export")) == .project("csv-export"))
        #expect(title(.chat("csv-export")) == .project("csv-export"))
        #expect(title(.project("a\u{202E}b")) == .project("a⟨U+202E⟩b"))
        #expect(title(.card(61)) == .words("#61"))
        #expect(
            [.quiet, .routines, .runs].map { title($0)?.words }
                == ["Quiet projects", "Routines", "Runs"])
        for place in [Place.bot("qa"), .run(152), .routine("nightly-e2e")] {
            #expect(title(place) == nil, "its own head says it")
        }
        let notes = try await Demo(factory: "notes-app").store
        #expect(BarTitle(.lead, in: notes) == .project("all"), "a factory without a lead")
        let link = StagedLink()
        link.refuse(.projectList, "not now")
        let early = try await Demo(link: link).store
        #expect(BarTitle(.lead, in: early) == .words("The lead"), "until its name is known")
        #expect(BarTitle(.lead, in: nil) == .words("The lead"))
        #expect(LeadTab(early) == LeadTab(name: "The lead"), "two bubbles until then")
    }

    /// The system drops a title that doesn't fit, or folds the bar: so the
    /// factory's name is given only the room there is.
    @Test func theFactorysNameGivesWayToTheLeads() {
        // As iOS 27.3 has a phone's bar: a button begins 16 from the edge,
        // with 10 before and after what's in it.
        for wide in [CGFloat(375), 393, 402, 440] {
            let lead = BarRoom(wide: wide, title: 66)
            let button = 16 + 20 + lead.mostFactory
            #expect(button + Space.s == (wide - 66) / 2, "up to the title in the middle")
            #expect(lead.mostTitle > 66, "which is whole")
            let long = BarRoom(wide: wide, title: 900)
            #expect(long.mostFactory == Space.tap && long.mostTitle < wide - 2 * 80)
            let none = BarRoom(wide: wide)
            #expect(none.mostFactory > lead.mostFactory, "without one, up to the mark")
            #expect(16 + 20 + none.mostFactory < wide - 64)
        }
        #expect(BarRoom().mostFactory == 0 && BarRoom().mostTitle == 0)
    }

    @Test func theBarDoesntGrowWithTheText() {
        let width = { (size: DynamicTypeSize, label: any View) in
            NSHostingView(rootView: AnyView(label).environment(\.dynamicTypeSize, size))
                .fittingSize.width
        }
        let spark = Spark(look: Sparks(bots: ["lead"])["lead"])
        for title in [BarTitle.lead(spark, "Travis"), .project("csv-export"), .words("#61")] {
            let views = BarTitleView(title: title)
            #expect(width(.large, views) == width(.accessibility5, views), "\(title.words)")
        }
    }

    @Test func aNarrowedNameTakesNoMoreThanItNeeds() {
        let width = { (most: CGFloat) in
            NSHostingView(
                rootView: Narrowed(width: most) {
                    FactoryLabel(name: "acme-storefront", waitsElsewhere: true)
                }
            ).fittingSize.width
        }
        let whole = width(1_000)
        #expect(whole < 200 && width(whole) == whole)
        #expect(width(90) <= 90)
    }

    @Test func theWaitingMarkOpensTheLeadsTabAndLeavesTheOneYoureOn() {
        let whereabouts = Whereabouts()
        whereabouts.push(.run(1))
        whereabouts.tap(.projects)
        whereabouts.push(.card(62))
        whereabouts.openLead()
        #expect(whereabouts.tab == .lead)
        #expect(whereabouts.open == [.lead: [], .projects: [.card(62)]])
        whereabouts.openLead()
        #expect(whereabouts.open == [.lead: [], .projects: [.card(62)]])
        #expect(whereabouts.toTop == [:], "it isn't a tap on the tab in front")
    }

    @Test func aBotSaysItsStateWithAMarkAndAWord() async throws {
        let demo = try await Demo()
        var bot = try #require(demo.store.bots.value)[5]
        for (status, said) in [
            (Word<BotStatus>.known(.queued), "circle-fill queued · 2 min"),
            (.known(.interrupted), "stop-fill interrupted"), (.other("dreaming"), "dreaming"),
        ] {
            bot.status = status
            #expect(drawn(demo.seen().second(of: bot)) == said)
            #expect(drawn(demo.seen().lead(of: bot)) == "✷", "only a working one's differs")
        }
        // An ask this app can't name is only said to be one.
        bot.status = .known(.waiting)
        #expect(drawn(demo.seen().second(of: bot)) == "tray asks you")
    }

    /// DESIGN.md's table of a status: the color is in the mark, not in the
    /// word.
    @Test func onlyAStatesMarkHasItsColor() {
        let paints = { (tone: Standing.Tone) in [Paint(markOf: tone), Paint(wordOf: tone)] }
        #expect(paints(.accent) == [.accentFill, .text])
        #expect(paints(.good) == [.good, .muted])
        #expect(paints(.muted) == [.muted, .muted])
        #expect(paints(.bad) == [.bad, .text])
    }

    /// What failed has one mark in one color, the soft red, wherever it
    /// stands, and its words say it: the full red is left to what stopped
    /// and to a warning.
    @Test func whatFailedHasOneColorAndSaysSoInWords() {
        let failed = Standing(.failed, "failed", .bad)
        #expect(Paint(markOf: failed) == .badSoft && Paint.failed == .badSoft)
        #expect(Paint(wordOf: failed.tone) == .text, "the word is what's read")
        #expect(Paint(markOf: Standing(.stopped, "stopped", .bad)) == .bad)
        #expect(Paint(markOf: Standing(.asks, "asks you", .accent)) == .accentFill)
    }

    /// It waits for your word that it's done, and says so in the project.
    @Test func aFinishedCardSaysSo() async throws {
        let card = CardInfo(
            number: 61, column: .known(.inProgress), title: "x", priority: .known(.normal),
            assignee: .bot("developer"), updatedAtMs: 0,
            run: CardRun(number: 1, bot: "developer", status: .known(.completed)))
        let demo = try await Demo(link: StagedLink(answers: StagedLink.finished))
        #expect(drawn(demo.seen().second(of: card)) == "developer · tray finished")
        #expect(drawn(demo.seen().lead(of: card)) == "✢", "nobody is at work")
        let missed = StagedLink.finished[.approvalList]?.replacing(
            #""starts": []"#, with: #""starts": [], "missed": {"again": true}"#)
        let link = StagedLink(answers: [.approvalList: try #require(missed)])
        let again = try await Demo(link: link)
        #expect(drawn(again.seen().second(of: card)) == "developer · tray didn't come in")
    }

    /// On the Mac it's at work, and its spark turns there too.
    @Test func aRunThatWaitsForAnotherBotIsAtWork() async throws {
        let demo = try await Demo()
        var run = try #require(demo.store.runs.value?.first { $0.bot == "developer" && $0.isActive })
        (run.status, run.waitReason) = (.known(.waiting), .known(.question))
        let told = demo.seen().told(.going(run))
        #expect(drawn(told.second) == "developer · circle-fill working · 13 min")
        #expect(drawn(told.lead) == "✢ working")
        run.waitReason = .known(.permission)
        #expect(drawn(demo.seen().told(.going(run)).lead) == "✢")
        var card = CardInfo(
            number: 1, column: .known(.inProgress), title: "x", priority: .known(.normal),
            assignee: .bot("developer"), updatedAtMs: 0,
            run: CardRun(
                number: 1, bot: "developer", status: .known(.waiting),
                waitReason: .known(.question)))
        #expect(drawn(demo.seen().second(of: card)) == "developer · circle-fill working")
        #expect(drawn(demo.seen().lead(of: card)) == "✢ working")
        card.run?.waitReason = .known(.you)
        #expect(drawn(demo.seen().second(of: card)) == "developer · tray asks you")
    }

    @Test func aRunThatWasStoppedSaysSoUnderDoneLately() async throws {
        let demo = try await Demo()
        var run = try #require(demo.store.runs.value?.last)
        run.status = .known(.cancelled)
        let told = demo.seen().told(.ended(run))
        #expect(told.name == "#58 Paginate GET /orders")
        #expect(drawn(told.second) == "developer · stop-fill stopped · yesterday 15:20")
        #expect(told.opens == .run(147))
    }

    @Test func aBotThatsGoneIsADotInMuted() async throws {
        let demo = try await Demo()
        var run = try #require(demo.store.runs.value?.first)
        run.bot = "ghost"
        let lead = demo.seen().told(.going(run)).lead
        #expect(lead == .spark(Spark(look: nil, works: true)))
        let ghost = Spark(look: nil, works: true)
        #expect(ghost.shown(at: .now, isStill: false) == "·" && ghost.paint == .muted)
    }

    @Test func aWorkflowsRoutineAndAnUnknownAssigneeAreShownAsSent() async throws {
        let seen = try await Demo().seen()
        let routine = RoutineInfo(name: "heal", action: .workflow("fix"), switch: .known(.on))
        let told = seen.told(.due(routine, atMs: seen.moment.ms))
        #expect(drawn(told.second) == "workflow fix · 10:44")
        #expect(told.lead == .none, "a workflow has no spark")
        var card = CardInfo(
            number: 1, column: .known(.ready), title: "x", priority: .known(.normal),
            updatedAtMs: 0)
        for (assignee, lead, said) in [
            (Actor.you, "circle-dashed muted", "you"), (.forge, "circle-dashed muted", "Forge"),
            (.other("robot"), "circle-dashed muted", "robot"), (.bot("ghost"), "·", "ghost"),
        ] {
            card.assignee = assignee
            #expect(drawn(seen.lead(of: card)) == lead)
            #expect(drawn(seen.second(of: card)) == said)
        }
    }

    @Test func aTapOnTheTabInFrontGoesToItsFirstScreenAndThenToItsTop() {
        let whereabouts = Whereabouts()
        #expect(whereabouts.tab == .lead, "where what waits for you stands")
        whereabouts.tap(.projects)
        whereabouts.push(.project("shop"))
        whereabouts.tap(.factory)
        whereabouts.push(.card(62))
        #expect(whereabouts.tab == .factory)
        #expect(
            whereabouts.open == [.projects: [.project("shop")], .factory: [.card(62)]],
            "each tab keeps its place")
        whereabouts.tap(.factory)
        #expect(whereabouts.open[.factory] == [])
        #expect(whereabouts.toTop == [:], "where it was left")
        whereabouts.tap(.factory)
        #expect(whereabouts.toTop == [.factory: 1])
        #expect(whereabouts.open[.projects] == [.project("shop")])
        whereabouts.show("acme")
        #expect(whereabouts.open == [:])
    }

    @Test func whatIsWrittenFollowsYouBetweenTheTabsAndStaysWithItsFactory() {
        let whereabouts = Whereabouts()
        whereabouts.draft = "@ops"
        whereabouts.show("acme")
        #expect(whereabouts.draft == "@ops", "written before the first factory came")
        whereabouts.tap(.projects)
        whereabouts.push(.card(62))
        #expect(whereabouts.draft == "@ops")
        whereabouts.show("notes-app")
        #expect(whereabouts.draft == "")
        whereabouts.draft = "@writer"
        whereabouts.show("acme")
        #expect(whereabouts.draft == "@ops")
        whereabouts.show("notes-app")
        #expect(whereabouts.draft == "@writer")
    }

    @Test func thePromptSaysWhomItWritesTo() async throws {
        let store = try await Demo().store
        let hint = try #require(Hint(store.leader, bots: store.bots.value))
        #expect(hint.shown(isLarge: false) == "Ask Travis · @ another bot")
        #expect(hint.shown(isLarge: true) == "Ask Travis")
        #expect(hint.spoken == "Ask Travis, or another bot with @")
        let before = try #require(Hint(.unknown, bots: nil), "until its name is read")
        #expect(before.shown(isLarge: false) == "Ask the lead · @ another bot")
        #expect(before.shown(isLarge: true) == "Ask the lead")
        #expect(Hint(.nobody, bots: store.bots.value) == .nameABot)
        #expect(Hint(.nobody, bots: []) == nil, "nobody would get it")
    }

    @Test func thePromptGrowsToSixLinesOrAsFarAsTheBar() {
        let lines = { (room: CGFloat, size: DynamicTypeSize) in
            Prompt.lines(in: room, Measures(size), isStacked: size.isAccessibilitySize)
        }
        #expect(lines(.infinity, .large) == 6)
        #expect(lines(424, .large) == 6)
        // 50 around the words, so four lines of 22 need 138.
        #expect(lines(138, .large) == 4 && lines(137, .large) == 3)
        #expect(lines(402, .accessibility3) == 6 && lines(330, .accessibility3) == 4)
        #expect(lines(10, .large) == 1)
    }

    /// Where on the prompt a drag may start is the system's hit testing,
    /// which a Mac's test can't reach: it's tried in the Simulator.
    @Test func onlyADragDownClosesTheKeyboard() {
        let closes = { (across: CGFloat, down: CGFloat) in
            Prompt.closesKeyboard(CGSize(width: across, height: down))
        }
        #expect(closes(0, 10) && closes(-9, 10))
        #expect(!closes(0, -10) && !closes(10, 0) && !closes(-10, 10))
    }
}

/// Which frame of a spark shows when.
@MainActor
@Suite struct TurningSparks {
    private let start = Date(timeIntervalSinceReferenceDate: 0.01)

    private func frames(_ spark: Spark, isStill: Bool = false) -> [Character] {
        (0..<9).map { spark.shown(at: start + Double($0) * 0.22, isStill: isStill) }
    }

    @Test func aWorkingOneGoesThroughTheTerminalsFrames() async throws {
        let demo = try await Demo()
        let bots = try #require(demo.store.bots.value)
        guard case .spark(let ops) = demo.seen().lead(of: bots[5]) else {
            Issue.record("a bot has a spark")
            return
        }
        #expect(frames(ops) == ["✢", "✶", "✻", "✽", "✻", "✶", "✢", "·", "✢"])
        #expect(ops.shown(at: start + 0.2, isStill: false) == "✢", "a frame stands 220 ms")
        #expect(Set(frames(ops, isStill: true)) == ["✷"], "with Reduce Motion it's its own")
    }

    @Test func itStandsStillWhileTheMacIsAwayOrTheBotIsQuiet() async throws {
        let demo = try await Demo()
        let bots = try #require(demo.store.bots.value)
        let run = try #require(demo.store.runs.value?.first)
        let away = demo.seen(isAway: true)
        #expect(drawn(away.second(of: bots[5])) == "circle-fill working", "and no minutes")
        let still = [
            away.lead(of: bots[5]), away.told(.going(run)).lead, demo.seen().told(.ended(run)).lead,
        ]
        for lead in still + bots.dropLast().map(demo.seen().lead) {
            guard case .spark(let spark) = lead else {
                Issue.record("a bot has a spark")
                continue
            }
            #expect(Set(frames(spark)) == [spark.look?.center], "\(spark)")
        }
    }
}

/// A line may break before `/export` and not after its slash.
@Test func aSlashHoldsToTheWordItStarts() {
    let line = "The docs site shows a 404 on /export. Find out why."
    /// Where a line `width` wide ends, as the system breaks it.
    let breaks = { (text: String, width: Double) -> String in
        let set = NSAttributedString(
            string: text, attributes: [.font: NSFont.systemFont(ofSize: 17)])
        let count = CTTypesetterSuggestLineBreak(CTTypesetterCreateWithAttributedString(set), 0, width)
        return String(text.utf16.prefix(count)) ?? ""
    }
    let widths = stride(from: 100.0, to: 400, by: 1)
    #expect(widths.contains { breaks(line, $0).hasSuffix("/") }, "else this shows nothing")
    #expect(!widths.contains { breaks(held(line), $0).hasSuffix("/\u{2060}") })
    #expect(!widths.contains { breaks(held(line), $0).hasSuffix("/") })
    #expect(held("GET /a/b (/c) d/e") == "GET /\u{2060}a/b (/\u{2060}c) d/e")
}

/// A bot, a routine or a message can be named by anyone: whatever hides or
/// turns text in one is marked in every line that says it.
@MainActor
@Test func noLineOfAFactoryHidesAnything() async throws {
    let seen = try await Demo().seen()
    let bad = "a\u{202E}b"
    let bot = BotInfo(id: bad, name: bad, description: bad, status: .known(.idle))
    let project = ProjectInfo(
        name: bad, about: bad, bots: [bad], answers: nil, open: 0, waits: false, lastAtMs: 0,
        quiet: false, folder: bad, main: false)
    let card = CardInfo(
        number: 1, column: .known(.ready), title: bad, priority: .known(.normal),
        updatedAtMs: 0)
    var run = RunSummary(
        number: 1, bot: bad, channel: bad, status: .known(.failed), createdAtMs: 0,
        updatedAtMs: 0, error: bad)
    let nameless = run
    run.asked = bad
    let asked = run
    run.routine = bad
    let started = run
    run.status = .known(.completed)
    run.said = bad
    let routine = { (action: RoutineAction) in
        RoutineInfo(name: bad, action: action, switch: .known(.on))
    }
    let lines: [Overview.Line] = [
        .failed(nameless), .going(nameless), .going(asked), .going(started), .ended(started),
        .ended(run), .tripped(routine(.bot(bad))), .due(routine(.bot(bad)), atMs: 0),
        .due(routine(.workflow(bad)), atMs: 0), .due(routine(.other(bad)), atMs: 0),
    ]
    let told = lines.map(seen.told).flatMap { [$0.title, $0.second?.spoken].compactMap(\.self) }
    let others = [
        seen.second(of: bot), seen.second(of: project), seen.second(ofQuiet: project),
        seen.second(of: BotInfo(id: "x", name: "x", description: "x", status: .other(bad))),
    ]
    let about = About(project: project, leader: .bot(bot)).facts.map(\.value)
    let title = [inALine(card.title), LeadTab(name: inALine(bot.name)).name]
    for words in told + others.map({ $0?.spoken ?? "" }) + about + title + project.paragraphs {
        #expect(words.contains("a⟨U+202E⟩b") && !words.unicodeScalars.contains("\u{202E}"))
    }
}
