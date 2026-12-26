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
                "factory.list", "project.list acme", "run.list acme",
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
        ("message.posted", "channel:csv-export", ["channel.history acme csv-export"]),
        ("message.posted", "channel:order-search", []),
        ("message.posted", "channel:csv-import", ["project.list acme"]),
        ("approval.requested", "approval:45", ["approval.list acme", "project.list acme"]),
        ("card.moved", "card:62", ["board.show acme csv-export", "project.list acme"]),
        ("card.moved", "card:59", ["board.show acme shop", "project.list acme"]),
        (
            "card.created", "card:67",
            [
                "board.list acme", "board.show acme csv-export", "board.show acme shop",
                "project.list acme",
            ]
        ),
        ("project.changed", "factory", ["board.list acme", "project.list acme"]),
        ("channel.created", "channel:@qa", []),
        ("routine.fired", "routine:nightly-e2e", ["routine.list acme"]),
        ("artifact.saved", "artifact:1", []),
        ("memory.saved", "memory:1", []),
        ("dream.started", "dream:1", []),
    ])
    func anEventLeadsToTheRightRequest(kind: String, subject: String, asks: [String]) async throws {
        let world = try await World.open()
        let store = try world.acme
        store.show([.runs, .routines, .usage, .boards, .board(project: "shop")])
        await world.session.settled()
        // Another project was open for a while.
        store.show([.runs, .board(project: "csv-export"), .newest(in: "csv-export")])
        await world.session.settled()
        #expect(try await world.happen(kind, subject) == asks)
    }

    @Test func aFactoryLoadedAgainIsReadWhole() async throws {
        let world = try await World.open()
        #expect(
            try await world.happen("factory.loaded", "factory") == [
                "approval.list acme", "bot.list acme", "factory.list", "project.list acme",
                "run.list acme",
            ])
    }

    @Test func whatNoScreenHasShownIsntAskedFor() async throws {
        let world = try await World.open()
        #expect(try await world.happen("routine.fired", "routine:x") == [])
        #expect(try await world.happen("card.moved", "card:62") == ["project.list acme"])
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
        let asks = { world.link.asked().count { $0 == "approval.list acme" } }
        #expect(asks() == 1)
        world.link.letGo()
        await store.settled()
        #expect(asks() == 1)
    }

    @Test func aChatHasNewsUntilItsOpened() async throws {
        let world = try await World.open()
        let store = try world.acme
        #expect(!store.hasNews(in: "@ops"))
        try await world.happen("message.posted", "channel:@ops")
        #expect(store.hasNews(in: "@ops"))
        #expect(!store.hasNews(in: "all"))
        store.opened(.bot("ops"))
        #expect(!store.hasNews(in: "@ops"))
        try await world.happen("message.posted", "channel:@ops")
        #expect(store.hasNews(in: "@ops"))
        #expect(!store.hasNewsInLeadsChat)
    }

    /// What names the lead by its id is its chat's too.
    @Test(arguments: ["all", "@lead"])
    func theLeadsChatHasNewsHoweverItsNamed(place: String) async throws {
        let world = try await World.open()
        let store = try world.acme
        try await world.happen("message.posted", "channel:\(place)")
        #expect(store.hasNewsInLeadsChat)
        store.opened(.lead)
        #expect(!store.hasNewsInLeadsChat)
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
        // That's not the Mac's fault.
        let unread = "This app can't read what your Mac answered."
        for method in [ForgeWire.Method.botList, .factoryList, .channelHistory] {
            world.link.fail(method, .unreadable)
        }
        store.retry([.bots, .chat(.lead)])
        await store.settled()
        #expect(store.bots.problem == unread)
        #expect(store.chat(.lead).problem == unread)
        #expect(store.bots.value?.count == 6)
        world.link.lose(.macAway)
        try await world.until { !world.session.isOpen }
        try await world.connect()
        #expect(world.session.factories.problem == unread)
        world.link.fail(.botList, nil)
        store.retry([.bots])
        await store.settled()
        #expect(store.bots.problem == nil)
    }

    @Test func aCardsTitleComesWithItsBoard() async throws {
        let world = try await World.open()
        let store = try world.acme
        let shop: Set<Need> = [.boards, .board(project: "shop")]
        store.show(shop)
        await store.settled()
        #expect(world.link.asked().sorted() == ["board.list acme", "board.show acme shop"])
        #expect(store[board: "shop"].value?.cards.count == 4)
        store.show(shop)
        await store.settled()
        #expect(world.link.asked() == [], "it has them")
        #expect(store.title(ofCard: 59) == "Retry a failed payment")
        #expect(store.boardsOfRuns == [.board(project: "csv-export")])
        #expect(store.title(ofCard: 62) == nil, "until that board is read")
        store.show(store.boardsOfRuns)
        await store.settled()
        #expect(store.title(ofCard: 62) == "Export button")
    }

    @Test func aProjectsNewestMessagesAreItsOwn() async throws {
        let world = try await World.open()
        let store = try world.acme
        store.show([.newest(in: "csv-export"), .newest(in: "order-search")])
        await store.settled()
        #expect(
            world.link.asked().sorted()
                == ["channel.history acme csv-export", "channel.history acme order-search"])
        #expect(store[newest: "csv-export"].value?.count == 5)
        #expect(store[newest: "order-search"].value == [], "nothing was said there")
        #expect(store[newest: "shop"].value == nil, "nobody asked")
        world.link.fail(.channelHistory, .refused(RpcError(code: 3, message: "not now")))
        store.retry([.newest(in: "csv-export")])
        await store.settled()
        #expect(store[newest: "csv-export"].problem == "not now")
        #expect(store[newest: "csv-export"].value?.count == 5, "what was there stays")
    }

    @Test func projectsStandAsTheMacHasThem() async throws {
        let store = try await World.open().acme
        #expect(
            store.busyProjects.map(\.name) == ["shop", "csv-export", "order-search"],
            "the main one, then the newest")
        #expect(
            store.quietProjects.map(\.name)
                == ["csv-import", "checkout-retry", "new-shop-page", "invoice-pdf"],
            "the last used first")
    }

    /// The made-up factory agrees with itself.
    @Test func everyProjectHasItsOwnCards() async throws {
        let store = try await World.open().acme
        store.show([.boards])
        await store.settled()
        var all = 0
        for project in store.projects.value ?? [] {
            store.show([.board(project: project.name)])
            await store.settled()
            let cards = try #require(store[board: project.name].value?.cards)
            let open: [Word<CardColumn>] = [.known(.ready), .known(.inProgress), .known(.review)]
            #expect(cards.count { open.contains($0.column) } == project.open, "\(project.name)")
            let listed = store.boards.value?.first { $0.project == project.name }
            #expect(cards.map(\.number).sorted() == listed?.numbers, "\(project.name)")
            all += cards.count
        }
        #expect(all == 8)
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
                "bot.list notes-app", "project.list notes-app", "run.list notes-app",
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
