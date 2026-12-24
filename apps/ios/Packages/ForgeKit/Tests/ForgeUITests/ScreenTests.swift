import ForgeDemo
import ForgeText
import Foundation
import ImageIO
import SwiftUI
import Testing
import UniformTypeIdentifiers

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeUI
@testable import ForgeWire

/// The app on the made-up factory, as it stands in the mockups.
@MainActor
struct Demo {
    let session: Session
    let store: FactoryStore

    init(factory: String = "acme") async throws {
        session = Session(link: DemoLink(), clock: .demo())
        session.start()
        for _ in 0..<2_000 where session.shown?.hasNews(in: "csv-export") != true {
            try await Task.sleep(for: .milliseconds(1))
        }
        await session.settled()
        session.choose(factory)
        store = try #require(session.shown)
        store.show([.boards, .board(project: store.openBoard), .routines, .usage])
        await session.settled()
        store.show(store.boardsOfRuns)
        await session.settled()
    }

    func seen(isAway: Bool = false) -> Seen {
        let clock = session.clock
        return Seen(store, at: Moment(clock.now(), calendar: clock.calendar), isAway: isAway)
    }
}

/// A second line as it's drawn, its marks by name.
private func drawn(_ line: SecondLine?) -> String? {
    line?.parts.map { part in
        switch part {
        case .words(let words): words
        case .status(let standing):
            (standing.mark.map { Symbol($0).rawValue + " " } ?? "") + standing.word
        case .bot(let bot, let look): (look.map { "\($0.center) " } ?? "· ") + bot
        }
    }
    .joined(separator: " · ")
}

@MainActor
@Suite struct MadeUpFactory {
    @Test func theBotsReadAsInTheMockup() async throws {
        let demo = try await Demo()
        let bots = try #require(demo.store.bots.value)
        #expect(bots.map(\.name) == ["lead", "developer", "designer", "reviewer", "qa", "ops"])
        #expect(
            bots.map { drawn(demo.seen().second(of: $0)) } == [
                "Plans the work and writes the cards",
                "diamond.fill asks you · to run a command",
                "diamond.fill asks you · which mock to build for #62",
                "Reads every change before it lands",
                "Tests what the others built",
                "circle.fill working · 2 min",
            ])
        #expect(drawn(demo.seen(isAway: true).second(of: bots[5])) == "circle.fill working")
        let channels = try #require(demo.store.channels.value)
        #expect(channels.map { $0.who(among: bots) } == ["every bot", "lead, developer, designer"])
        #expect(
            ["@lead", "@ops", "all", "csv-export"].map(demo.store.hasNews)
                == [false, true, false, true])
    }

    @Test func theBoardReadsAsInTheMockup() async throws {
        let demo = try await Demo()
        #expect(BoardScreen(session: demo.session, store: demo.store).title == "shop")
        let board = try #require(demo.store[board: "shop"].value)
        let columns = BoardList(board).columns
        #expect(columns.map(\.name) == ["Backlog", "Ready", "In progress", "Review", "Done"])
        #expect(columns.map { $0.cards.map(\.number) } == [[64, 65], [63], [61, 62], [], [58]])
        #expect(
            columns.flatMap(\.cards).map { drawn(demo.seen().second(of: $0)) } == [
                "✹ lead", "no bot yet", "✢ developer · waits for #61",
                "✢ developer · diamond.fill asks you", "❋ designer · diamond.fill asks you",
                "✢ developer",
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
                        let number = told.number.map { "#\($0) " } ?? ""
                        return [number + told.title, drawn(told.second), told.when]
                            .compactMap(\.self).joined(separator: " | ")
                    }
            }
        }
        #expect(
            lines(false) == [
                "Needs a look",
                "qa failed: playwright exited 1 | Check the export in Safari | yesterday 16:02",
                "heal-incident is off after failing",
                "Now",
                "#62 Export button | designer · diamond.fill asks you | 24 min",
                "#61 Export endpoint GET /orders.csv | developer · diamond.fill asks you | 13 min",
                "The docs site shows a 404 on /export, see the picture. Find out why. | ops · circle.fill working | 2 min",
                "Next",
                "board-summary | lead | 17:45",
                "nightly-e2e | qa | tomorrow 02:00",
                "Done lately",
                "The board has 2 cards in progress and nothing blocked. | lead · board-summary | yesterday 17:45",
                "Paginated GET /orders, with 3 tests. | developer | yesterday 15:20",
            ])
        #expect(lines(true)[4] == "#62 Export button | designer · diamond.fill asks you")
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
        #expect(demo.session.waitsElsewhere)
    }

    @Test func theOtherFactoryIsWhole() async throws {
        let demo = try await Demo(factory: "notes-app")
        #expect(demo.store.waiting == 1)
        let writer = try #require(demo.store.bots.value?.first)
        #expect(drawn(demo.seen().second(of: writer)) == "diamond.fill asks you · to go on")
        #expect(BoardScreen(session: demo.session, store: demo.store).title == "Board")
        #expect(demo.store.openableBoards == [nil])
    }
}

/// What a row says of states the made-up factory isn't in.
@MainActor
@Suite struct OtherStates {
    @Test func aBotIsReadAloudWithItsStatesWord() async throws {
        let demo = try await Demo()
        let bots = try #require(demo.store.bots.value)
        #expect(demo.seen().second(of: bots[1]).spoken == "asks you, to run a command")
        var bot = bots[5]
        for (status, said) in [
            (Word<BotStatus>.known(.queued), "circle.fill queued · 2 min"),
            (.known(.interrupted), "stop.fill interrupted"), (.other("dreaming"), "dreaming"),
        ] {
            bot.status = status
            #expect(drawn(demo.seen().second(of: bot)) == said)
        }
        // An ask this app can't name is only said to be one.
        bot.status = .known(.waiting)
        #expect(drawn(demo.seen().second(of: bot)) == "diamond.fill asks you")
    }

    @Test func aRunThatWasStoppedSaysSoUnderDoneLately() async throws {
        let demo = try await Demo()
        var run = try #require(demo.store.runs.value?.last)
        run.status = .known(.cancelled)
        let told = demo.seen().told(.ended(run))
        #expect(told.number == 58)
        #expect(told.title == "Paginate GET /orders")
        #expect(drawn(told.second) == "developer · stop.fill stopped")
        #expect(told.opens == .run(147))
    }

    @Test func aRunOfABotThatsGoneHasNoSpark() async throws {
        let demo = try await Demo()
        var run = try #require(demo.store.runs.value?.first)
        run.bot = "ghost"
        guard case .avatar(let avatar) = demo.seen().told(.going(run)).lead else {
            Issue.record("no avatar")
            return
        }
        #expect(avatar == Avatar(nil, .known(.idle)))
    }

    @Test func aWorkflowsRoutineAndAnUnknownAssigneeAreShownAsSent() async throws {
        let seen = try await Demo().seen()
        let routine = RoutineInfo(name: "heal", action: .workflow("fix"), switch: .known(.on))
        let told = seen.told(.due(routine, atMs: seen.moment.ms))
        #expect(drawn(told.second) == "workflow fix")
        guard case .none = told.lead else {
            Issue.record("a workflow has no spark")
            return
        }
        var card = CardInfo(
            number: 1, column: .known(.ready), title: "x", priority: .known(.normal),
            updatedAtMs: 0)
        for (assignee, said) in [
            (Actor.you, "you"), (.forge, "Forge"), (.other("robot"), "robot"),
            (.bot("ghost"), "· ghost"),
        ] {
            card.assignee = assignee
            #expect(drawn(seen.second(of: card)) == said)
        }
    }

    @Test func eachTabKeepsItsOwnPlaceUntilAnotherFactoryIsShown() {
        let whereabouts = Whereabouts()
        whereabouts.push(.chat("@ops"))
        whereabouts.tab = .board
        whereabouts.push(.card(62))
        #expect(whereabouts.open == [.bots: [.chat("@ops")], .board: [.card(62)]])
        whereabouts.startOver()
        #expect(whereabouts.open == [:])
    }

    @Test func aWorkingSparkGoesThroughTheTerminalsFrames() {
        let start = Date(timeIntervalSinceReferenceDate: 0.01)
        let frames = (0..<9).map { AvatarView.spinning(at: start + Double($0) * 0.22) }
        #expect(frames == Sparks.spin + Sparks.spin.prefix(1))
    }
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
