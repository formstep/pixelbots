import ForgeText
import ForgeWire
import Testing

@testable import ForgeLink
@testable import ForgeStore

@MainActor
@Suite struct Connecting {
    @Test func aConnectionLoadsWhatTheSpecSaysAndNoMore() async throws {
        let world = World()
        world.session.start()
        try await world.connect()
        let asked = world.link.asked()
        #expect(asked.first == "factory.list")
        #expect(
            asked.sorted() == [
                "approval.list acme", "approval.list notes-app", "bot.list acme",
                "channel.list acme", "factory.list", "run.list acme",
                "session.subscribe acme deltas", "session.subscribe notes-app",
            ])
        #expect(world.session.shownFactory?.name == "acme")
        #expect(world.session.shown?.waiting == 4)
        #expect(world.session.waitsElsewhere)
    }

    @Test func aNewConnectionAsksForWhatWasMissedAndForTheScreenInFront() async throws {
        let world = try await World.open()
        try world.acme.show([.runs, .usage])
        await world.session.settled()
        try await world.happen("message.posted", "channel:@ops")
        world.link.lose(.macAway)
        try await world.until { !world.session.isOpen }
        world.pass(60)
        _ = world.link.asked()
        try await world.connect()
        let asked = world.link.asked()
        #expect(asked.contains("session.subscribe acme since 901 deltas"))
        #expect(asked.contains("usage.summary acme"))

        world.link.lose(.macAway)
        try await world.until { !world.session.isOpen }
        world.pass(7 * 24 * 60 * 60)
        try await world.connect()
        #expect(world.link.asked().contains("session.subscribe acme deltas"), "too long ago")
    }

    @Test func afterALongTimeAwayItGoesOnFromTheNewestEvent() async throws {
        let world = try await World.open()
        try await world.happen("message.posted", "channel:@ops")
        world.link.lose(.macAway)
        try await world.until { !world.session.isOpen }
        world.pass(7 * 24 * 60 * 60)
        world.link.newest(5_000)
        try await world.connect()

        // Nothing happens, and it's gone again, for a minute this time.
        world.link.lose(.macAway)
        try await world.until { !world.session.isOpen }
        world.pass(60)
        _ = world.link.asked()
        try await world.connect()
        let asked = world.link.asked()
        #expect(asked.contains("session.subscribe acme since 5000 deltas"), "\(asked)")
    }

    @Test func whatIsReplayedOnlyMarksWhatIsNew() async throws {
        let world = try await World.open()
        world.link.hold(.subscribe)
        world.link.open()
        try await world.until { world.link.isHolding }
        _ = world.link.asked()
        let store = try world.acme
        for (seq, kind, subject) in [
            (901, "run.started", "run:9"), (902, "message.posted", "channel:all"),
        ] {
            world.link.happen(EventRecord(seq: seq, factory: "acme", kind: kind, subject: subject))
        }
        try await world.until { store.lastSeq == 902 }
        #expect(world.link.asked() == [])
        #expect(store.hasNews(in: "all"))
        world.link.letGo()
        await world.session.settled()
    }

    @Test func whatIsReplayedLateIsntReadAgain() async throws {
        let world = try await World.open()
        world.link.lose(.macAway)
        try await world.until { !world.session.isOpen }
        world.link.newest(903)
        try await world.connect()
        // The replay comes after forged's answer and the reads: 901 to 903.
        for _ in 901...903 {
            #expect(try await world.happen("run.started", "run:9") == [])
        }
        let asked = try await world.happen("run.started", "run:9")
        #expect(asked == ["bot.list acme", "run.list acme"], "904 is new")
    }

    @Test func aReplayCutShortIsAskedForAgain() async throws {
        let world = try await World.open()
        try await world.happen("message.posted", "channel:@ops")
        world.link.lose(.macAway)
        try await world.until { !world.session.isOpen }
        world.link.newest(905)
        try await world.connect()
        // Gone again before any of 902 to 905 came.
        world.link.lose(.macAway)
        try await world.until { !world.session.isOpen }
        _ = world.link.asked()
        try await world.connect()
        #expect(world.link.asked().contains("session.subscribe acme since 901 deltas"))
    }

    @Test func theReachLineSaysWhyAndHowOldTheScreenIs() async throws {
        let world = try await World.open()
        let calendar = world.session.clock.calendar
        world.link.lose(.macAway)
        try await world.until { world.session.reach != nil }
        world.pass(120)
        world.link.lose(.offline)
        try await world.until { world.session.reach?.kind == .offline }
        #expect(world.session.reach?.head == "This phone is offline")
        #expect(world.session.reach?.words(in: calendar) == "This is how things stood at 10:44.")
        #expect(try world.acme.bots.value?.count == 6, "what was there stays")

        world.link.lose(.macAway)
        try await world.until { world.session.reach?.kind == .macAway }
        #expect(world.session.reach?.head == "Your Mac isn't connected")
        #expect(
            world.session.reach?.words(in: calendar)
                == "It may be asleep or off, or Forge isn't running. This is how things stood at 10:44."
        )
        world.link.lose(.tooMany)
        try await world.until { world.session.reach?.kind == .tooMany }
        #expect(world.session.reach?.words(in: calendar) == "Trying again at 10:47.")
        world.link.lose(.relayAway)
        try await world.until { world.session.reach?.kind == .relayAway }
        #expect(world.session.reach?.head == "The relay isn't answering")

        // It stays until the screen has loaded again.
        world.link.hold(.botList)
        world.link.open()
        try await world.until { world.link.isHolding }
        #expect(world.session.reach != nil)
        world.link.letGo()
        await world.session.settled()
        #expect(world.session.reach == nil)
    }

    @Test func aShortLossSaysNothing() async throws {
        let world = World(grace: .seconds(60))
        world.session.start()
        try await world.connect()
        world.link.lose(.macAway)
        try await world.until { !world.session.isOpen }
        #expect(world.session.reach == nil)
        try await world.connect()
        #expect(world.session.reach == nil)
    }

    @Test func aScreenThatNeverLoadedDoesntSayHowThingsStood() async throws {
        let world = World()
        world.session.start()
        world.link.lose(.relayAway)
        try await world.until { world.session.reach != nil }
        #expect(world.session.reach?.words(in: world.session.clock.calendar) == "")
    }

    @Test func pullingDownWhileAwayTriesToConnect() async throws {
        let world = try await World.open()
        world.link.lose(.macAway)
        try await world.until { !world.session.isOpen }
        let before = world.link.connects
        await world.session.pull([.bots])
        #expect(world.link.connects == before + 1)
        #expect(world.link.asked() == [])
    }
}

/// docs/spec-ios.md §8.4: an event says what changed, and the store asks
/// for that again.
@MainActor
@Suite struct Events {
    @Test(arguments: [
        ("message.posted", "channel:all", []),
        ("run.started", "run:152", ["bot.list acme", "run.list acme"]),
        ("approval.requested", "approval:45", ["approval.list acme"]),
        ("card.moved", "card:62", ["board.show acme shop"]),
        ("card.created", "card:66", ["board.list acme", "board.show acme shop"]),
        ("channel.updated", "channel:all", ["channel.list acme"]),
        ("routine.fired", "routine:nightly-e2e", ["routine.list acme"]),
        ("artifact.saved", "artifact:1", []),
        ("memory.saved", "memory:1", []),
        ("dream.started", "dream:1", []),
    ])
    func anEventLeadsToTheRightRequest(kind: String, subject: String, asks: [String]) async throws {
        let world = try await World.open()
        try world.acme.show([.runs, .routines, .usage, .boards, .board(project: nil)])
        await world.session.settled()
        #expect(try await world.happen(kind, subject) == asks)
    }

    @Test func aFactoryLoadedAgainIsReadWhole() async throws {
        let world = try await World.open()
        #expect(
            try await world.happen("factory.loaded", "factory") == [
                "approval.list acme", "bot.list acme", "channel.list acme", "factory.list",
                "run.list acme",
            ])
    }

    @Test func whatNoScreenHasShownIsntAskedFor() async throws {
        let world = try await World.open()
        #expect(try await world.happen("routine.fired", "routine:x") == [])
        #expect(try await world.happen("card.moved", "card:62") == [])
    }

    @Test func aFactoryThatIsntShownOnlyKeepsItsAsks() async throws {
        let world = try await World.open()
        #expect(try await world.happen("run.started", "run:8", in: "notes-app") == [])
        let asked = try await world.happen("approval.requested", "approval:4", in: "notes-app")
        #expect(asked == ["approval.list notes-app"])
    }

    @Test func manyChangesAreOneRequestAndOneMoreAfterIt() async throws {
        let world = try await World.open()
        let store = try world.acme
        world.link.hold(.approvalList)
        for seq in 901...905 {
            let event = EventRecord(
                seq: seq, factory: "acme", kind: "approval.requested", subject: "approval:1")
            world.link.happen(event)
        }
        try await world.until { store.lastSeq == 905 && world.link.isHolding }
        #expect(world.link.asked() == ["approval.list acme"])
        world.link.letGo()
        await store.settled()
        #expect(world.link.asked() == ["approval.list acme"])
    }

    @Test func aChatHasNewsUntilItsOpened() async throws {
        let world = try await World.open()
        let store = try world.acme
        #expect(!store.hasNews(in: "@ops"))
        try await world.happen("message.posted", "channel:@ops")
        #expect(store.hasNews(in: "@ops"))
        #expect(!store.hasNews(in: "all"))
        store.opened(chat: "@ops")
        #expect(!store.hasNews(in: "@ops"))
        try await world.happen("message.posted", "channel:@ops")
        #expect(store.hasNews(in: "@ops"))
    }
}

@MainActor
@Suite struct Reading {
    @Test func aScreenAsksOnlyForWhatItDoesntHave() async throws {
        let world = try await World.open()
        let store = try world.acme
        store.show([.runs, .routines, .usage])
        await store.settled()
        #expect(world.link.asked().sorted() == ["routine.list acme", "usage.summary acme"])
        store.show([.runs, .routines, .usage])
        await store.settled()
        #expect(world.link.asked() == [])
        // No event says that tokens were used.
        world.pass(61)
        store.show([.runs, .routines, .usage])
        await store.settled()
        #expect(world.link.asked() == ["usage.summary acme"])
    }

    @Test func aReadThatFailsLeavesWhatWasThere() async throws {
        let world = try await World.open()
        let store = try world.acme
        let words = "the factory acme is being loaded again; try in a moment"
        world.link.fail(.botList, .refused(RpcError(code: 3, message: words)))
        await world.session.pull([.bots])
        #expect(store.bots.problem == words)
        #expect(store.bots.value?.count == 6)
        world.link.fail(.botList, .noAnswer)
        await world.session.pull([.bots])
        #expect(store.bots.problem == "Your Mac didn't answer.")
        world.link.fail(.botList, nil)
        store.retry([.bots])
        await store.settled()
        #expect(store.bots.problem == nil)
    }

    @Test func theFirstBoardIsTheOneForgedShows() async throws {
        let world = try await World.open()
        let store = try world.acme
        store.show([.boards, .board(project: store.openBoard)])
        await store.settled()
        #expect(world.link.asked().sorted() == ["board.list acme", "board.show acme"])
        #expect(store.openBoard == "shop")
        #expect(store.openableBoards == ["shop"])
        #expect(store[board: "shop"].value?.cards.count == 6)
        store.show([.boards, .board(project: store.openBoard)])
        await store.settled()
        #expect(world.link.asked() == [], "it's the same board")
        #expect(store.title(ofCard: 62) == "Export button")
        #expect(store.boardsOfRuns == [.board(project: "shop")])
    }

    @Test func aBotsRunAndItsAskAreFound() async throws {
        let store = try await World.open().acme
        let bots = try #require(store.bots.value)
        #expect(bots.map { store.run(of: $0)?.number } == [nil, 151, 150, nil, nil, 152])
        #expect(bots.map { store.ask(of: $0)?.id } == [nil, 42, 41, nil, nil, nil])
    }
}

@MainActor
@Suite struct Factories {
    @Test func anotherFactoryIsReadOnceItsShown() async throws {
        let world = try await World.open()
        try await world.happen("message.posted", "channel:all")
        world.session.choose("notes-app")
        await world.session.settled()
        #expect(world.session.shown?.bots.value?.map(\.id) == ["writer"])
        #expect(world.session.waitsElsewhere, "acme's four")
        // Its asks were kept; the pieces of its replies come from now on.
        #expect(
            world.link.asked().sorted() == [
                "bot.list notes-app", "channel.list notes-app", "run.list notes-app",
                "session.subscribe acme since 901", "session.subscribe notes-app since 900 deltas",
            ])
    }

    @Test func aFactoryLeftForAWhileReadsWhatChanged() async throws {
        let world = try await World.open()
        world.session.choose("notes-app")
        await world.session.settled()
        #expect(try await world.happen("run.started", "run:153") == [])
        world.session.choose("acme")
        await world.session.settled()
        let asked = world.link.asked().filter { !$0.hasPrefix("session.subscribe") }
        #expect(asked.sorted() == ["bot.list acme", "run.list acme"])
    }

    @Test func aFactoryThatIsntLoadedSaysWhyWhenItsChosen() async throws {
        let world = try await World.open()
        world.session.choose("old-site")
        await world.session.settled()
        #expect(world.session.shown?.bots.problem == "not loaded: forge.toml is missing")
        #expect(world.session.shown?.bots.value == nil)
    }
}
