import ForgeText
import Foundation
import SwiftUI
import Testing

@testable import ForgeStore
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
    case .channel: "#"
    case .symbol(let symbol, let paint): "\(symbol.rawValue) \(paint.rawValue)"
    case .none: ""
    }
}

@MainActor
@Suite struct MadeUpFactory {
    @Test func theBotsReadAsInTheMockup() async throws {
        let demo = try await Demo()
        let bots = try #require(demo.store.bots.value)
        #expect(bots.map(\.name) == ["lead", "developer", "designer", "reviewer", "qa", "ops"])
        #expect(
            bots.map { drawn(demo.seen().lead(of: $0)) }
                == ["✹", "✢", "❋", "✽", "✺", "✷ working"])
        #expect(
            bots.map { drawn(demo.seen().second(of: $0)) } == [
                "Plans the work and writes the cards",
                "diamond.fill asks you · to run a command",
                "diamond.fill asks you · which mock to build for #62",
                "Reads every change before it lands",
                "Tests what the others built",
                "circle.fill working · 2 min",
            ])
        let channels = try #require(demo.store.channels.value)
        #expect(channels.map { $0.who(among: bots) } == ["every bot", "lead, developer, designer"])
        #expect(
            ["@lead", "@ops", "all", "csv-export"].map(demo.store.hasNews)
                == [false, true, false, true])
    }

    @Test func theBoardReadsAsInTheMockup() async throws {
        let demo = try await Demo()
        let screen = BoardScreen(session: demo.session, store: demo.store)
        #expect(screen.project == "shop")
        #expect(screen.choices.isEmpty, "with one board there's nothing to choose")
        let board = try #require(demo.store[board: "shop"].value)
        let columns = BoardList(board).columns
        #expect(columns.map(\.name) == ["Backlog", "Ready", "In progress", "Review", "Done"])
        #expect(columns.map { $0.cards.map(\.number) } == [[64, 65], [63], [61, 62], [], [58]])
        let cards = columns.flatMap(\.cards)
        #expect(
            cards.map { drawn(demo.seen().lead(of: $0)) }
                == ["✹", "circle.dashed muted", "✢", "✢", "❋", "✢"])
        #expect(
            cards.map { drawn(demo.seen().second(of: $0)) } == [
                "lead", "no bot yet", "developer · waits for #61",
                "developer · diamond.fill asks you", "designer · diamond.fill asks you",
                "developer",
            ])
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
                "xmark bad | qa failed: playwright exited 1 | Check the export in Safari · yesterday 16:02",
                "xmark bad | heal-incident is off after failing",
                "Now",
                "❋ | #62 Export button | designer · diamond.fill asks you · 24 min",
                "✢ | #61 Export endpoint GET /orders.csv | developer · diamond.fill asks you · 13 min",
                "✷ working | The docs site shows a 404 on /export. Find out why. | ops · circle.fill working · 2 min",
                "Next",
                "✹ | board-summary | lead · 17:45",
                "✺ | nightly-e2e | qa · tomorrow 02:00",
                "Done lately",
                "✹ | The board has 2 cards in progress and nothing blocked. | lead · board-summary · yesterday 17:45",
                "✢ | Paginated GET /orders, with 3 tests. | developer · yesterday 15:20",
            ])
        #expect(lines(true)[4] == "❋ | #62 Export button | designer · diamond.fill asks you")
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
        #expect(drawn(demo.seen().second(of: writer)) == "diamond.fill asks you · to go on")
        #expect(BoardScreen(session: demo.session, store: demo.store).project == nil)
        #expect(demo.store.openableBoards == [nil])
    }

    @Test func severalBoardsAreAMenu() async throws {
        let demo = try await Demo(link: StagedLink.twoBoards)
        let screen = BoardScreen(session: demo.session, store: demo.store)
        #expect(screen.choices.map(\.name) == ["shop", "docs-site"])
        #expect(screen.choices.map(\.isChosen) == [true, false])
        screen.choices[1].choose()
        #expect(screen.project == "docs-site")
        #expect(screen.choices.map(\.isChosen) == [false, true])
    }
}

extension StagedLink {
    /// acme with a second project's board.
    static var twoBoards: StagedLink {
        StagedLink(answers: [
            .boardList: """
            [{"project": "shop", "linked": true, "cards": [], "numbers": [58, 61, 62, 63, 64, 65]},
             {"project": "docs-site", "linked": true, "cards": [], "numbers": []}]
            """
        ])
    }
}

/// What a row says of states the made-up factory isn't in.
@MainActor
@Suite struct OtherStates {
    @Test func aBotSaysItsStateWithAMarkAndAWord() async throws {
        let demo = try await Demo()
        var bot = try #require(demo.store.bots.value)[5]
        for (status, said) in [
            (Word<BotStatus>.known(.queued), "circle.fill queued · 2 min"),
            (.known(.interrupted), "stop.fill interrupted"), (.other("dreaming"), "dreaming"),
        ] {
            bot.status = status
            #expect(drawn(demo.seen().second(of: bot)) == said)
            #expect(drawn(demo.seen().lead(of: bot)) == "✷", "only a working one's differs")
        }
        // An ask this app can't name is only said to be one.
        bot.status = .known(.waiting)
        #expect(drawn(demo.seen().second(of: bot)) == "diamond.fill asks you")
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

    @Test func aRunThatWasStoppedSaysSoUnderDoneLately() async throws {
        let demo = try await Demo()
        var run = try #require(demo.store.runs.value?.last)
        run.status = .known(.cancelled)
        let told = demo.seen().told(.ended(run))
        #expect(told.name == "#58 Paginate GET /orders")
        #expect(drawn(told.second) == "developer · stop.fill stopped · yesterday 15:20")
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
            (Actor.you, "circle.dashed muted", "you"), (.forge, "circle.dashed muted", "Forge"),
            (.other("robot"), "circle.dashed muted", "robot"), (.bot("ghost"), "·", "ghost"),
        ] {
            card.assignee = assignee
            #expect(drawn(seen.lead(of: card)) == lead)
            #expect(drawn(seen.second(of: card)) == said)
        }
    }

    @Test func aTapOnTheTabInFrontGoesToItsFirstScreenAndThenToItsTop() {
        let whereabouts = Whereabouts()
        whereabouts.push(.chat("@ops"))
        whereabouts.tap(.board)
        whereabouts.push(.card(62))
        #expect(whereabouts.tab == .board)
        #expect(
            whereabouts.open == [.bots: [.chat("@ops")], .board: [.card(62)]],
            "each tab keeps its place")
        whereabouts.tap(.board)
        #expect(whereabouts.open[.board] == [])
        #expect(whereabouts.toTop == [:], "where it was left")
        whereabouts.tap(.board)
        #expect(whereabouts.toTop == [.board: 1])
        #expect(whereabouts.open[.bots] == [.chat("@ops")])
        whereabouts.show("acme")
        #expect(whereabouts.open == [:])
    }

    @Test func whatIsWrittenFollowsYouBetweenTheTabsAndStaysWithItsFactory() {
        let whereabouts = Whereabouts()
        whereabouts.draft = "@ops"
        whereabouts.show("acme")
        #expect(whereabouts.draft == "@ops", "written before the first factory came")
        whereabouts.tap(.board)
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
        let bots = try #require(try await Demo().store.bots.value)
        #expect(Hint(bots: nil) == .askLead, "until they're read")
        #expect(Hint(bots: bots) == .askLead)
        #expect(Hint(bots: Array(bots.dropFirst())) == .nameABot)
        #expect(Hint(bots: []) == nil, "nobody would get it")
        #expect(Hint.askLead.shown(isLarge: false) == "Ask lead · @ another bot")
        #expect(Hint.askLead.shown(isLarge: true) == "Ask lead")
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
        #expect(drawn(away.second(of: bots[5])) == "circle.fill working", "and no minutes")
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
    for words in told + [seen.second(of: bot).spoken] {
        #expect(words.contains("a⟨U+202E⟩b") && !words.unicodeScalars.contains("\u{202E}"))
    }
}
