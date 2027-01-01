import ForgeText
import ForgeWire
import Foundation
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
                "factory.list", "factory.work_state acme", "factory.work_state notes-app",
                "project.list acme", "run.list acme",
                "session.subscribe acme deltas", "session.subscribe notes-app",
            ])
        #expect(world.session.shownFactory?.name == "acme")
        #expect(world.session.shown?.waiting == 3)
        #expect(world.session.waitsElsewhere)
    }

    @Test func aNewConnectionAsksForWhatWasMissedAndForTheScreenInFront() async throws {
        let world = try await World.open()
        try world.acme.show([.runs, .usage])
        await world.session.settled()
        try await world.happen("message.posted", "channel:@mobile")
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
        try await world.happen("message.posted", "channel:@mobile")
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
        try await world.happen("message.posted", "channel:@mobile")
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
                == "It may be asleep or off, or Pixelbots isn't running. This is how things stood at 10:44."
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

    /// The line comes with the first reason, and that stands until another is
    /// known. A try that fails as the last did isn't news to VoiceOver.
    @Test func aLossWithoutAReasonIsSaidOnceOneIsKnown() async throws {
        let world = try await World.open()
        world.link.lose(.unknown)
        try await world.until { !world.session.isOpen }
        try await Task.sleep(for: .milliseconds(30))
        #expect(world.session.reach == nil)
        world.link.lose(.relayAway)
        try await world.until { world.session.reach?.kind == .relayAway }
        let said = world.session.reach
        for why in [Why.unknown, .relayAway] {
            world.pass(30)
            world.link.lose(why)
            try await Task.sleep(for: .milliseconds(30))
            #expect(world.session.reach == said, "\(why)")
        }
        // Once it's back, the old reason is gone too.
        try await world.connect()
        #expect(world.session.reach == nil)
        world.link.lose(.unknown)
        try await world.until { !world.session.isOpen }
        try await Task.sleep(for: .milliseconds(30))
        #expect(world.session.reach == nil)
    }

    @Test func whoComesBackIsntToldOfTheTimeAway() async throws {
        let world = try await World.open()
        world.link.lose(.macAway)
        try await world.until { world.session.reach != nil }
        world.session.leave()
        try await world.until { world.session.reach == nil }
        world.session.comeBack()
        world.link.lose(.macAway)
        try await world.until { world.session.reach != nil }
        #expect(
            world.session.reach?.words(in: world.session.clock.calendar).hasSuffix("at 10:44.")
                == true)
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
        // A card may stand otherwise, and which isn't said.
        (
            "run.started", "run:152",
            ["board.show acme checkout", "bot.list acme", "card.show acme", "run.list acme"]
        ),
        ("message.posted", "channel:checkout", ["channel.history acme checkout"]),
        ("message.posted", "channel:mobile till", []),
        ("message.posted", "channel:csv import", ["project.list acme"]),
        (
            "approval.requested", "approval:45",
            [
                "approval.list acme", "board.show acme checkout", "card.show acme",
                "project.list acme",
            ]
        ),
        // A run says its card's title, which may be another now.
        (
            "card.changed", "card:40",
            ["board.show acme checkout", "card.show acme", "project.list acme", "run.list acme"]
        ),
        ("card.moved", "card:83", ["board.show acme shop", "project.list acme", "run.list acme"]),
        (
            "card.created", "card:120",
            [
                "board.list acme", "board.show acme checkout", "board.show acme shop",
                "project.list acme", "run.list acme",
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
        store.show([.runs, .board(project: "checkout"), .newest(in: "checkout"), .card(40)])
        await world.session.settled()
        #expect(try await world.happen(kind, subject) == asks)
    }

    /// The board it left is the only one that says it has the card.
    @Test func aCardThatMovesToAnotherProjectIsReadOnBothBoards() async throws {
        let world = try await World.open()
        let store = try world.acme
        store.show([.boards, .board(project: "shop"), .board(project: "checkout")])
        await store.settled()
        let line = #"{"seq": 7, "factory": "acme", "ts_ms": 1, "kind": "card.changed", "subject": "card:83", "data": {"number": 83, "changed": ["project"], "from_project": "shop", "to_project": "checkout", "by": "you"}}"#
        let said = try Wire.decode(EventRecord.self, from: Data(line.utf8))
        #expect(said.data?.toProject == "checkout")
        #expect(
            try await world.happen("card.changed", "card:83", said.data) == [
                "board.list acme", "board.show acme checkout", "board.show acme shop",
                "project.list acme", "run.list acme",
            ])
        #expect(
            try await world.happen("card.changed", "card:83", .init()) == [
                "board.show acme shop", "project.list acme", "run.list acme",
            ], "one that stays")
    }

    /// What's too long for one answer to a phone is asked for again, half as
    /// many each time.
    @Test(arguments: [
        (Need.runs, ForgeWire.Method.runList), (.asks, .approvalList),
        (.chat(.project("shop")), .channelHistory), (.newest(in: "shop"), .channelHistory),
        (.fires(of: "nightly-e2e"), .routineHistory),
    ])
    func aListTooLongForOneAnswerIsAskedForInPart(_ need: Need, _ method: ForgeWire.Method) async throws {
        let world = try await World.open()
        let store = try world.acme
        world.link.fits(3, in: method)
        store.retry([need])
        await store.settled()
        let limits = world.link.limits
        #expect(limits.last.map { $0 <= 3 } == true && limits == limits.sorted(by: >), "\(limits)")
        #expect(zip(limits, limits.dropFirst()).allSatisfy { $1 == $0 / 2 }, "\(limits)")
        #expect(store.isWanted(need), "it was read")

        // One that not even one of fits in says so, and isn't asked for on and on.
        world.link.fits(0, in: method)
        store.retry([need])
        await store.settled()
        #expect(world.link.limits.last == 1)
    }

    @Test func anotherRefusalIsTheLastWord() async throws {
        let world = try await World.open()
        let store = try world.acme
        _ = world.link.asked()
        world.link.fail(.runList, .refused(RpcError(code: 3, message: "the answer is too long for a phone; ask for less")))
        store.retry([.runs])
        await store.settled()
        #expect(world.link.asked() == ["run.list acme"])
        #expect(store.runs.problem == "the answer is too long for a phone; ask for less")
    }

    /// How a card stands changes with its run and with an answer. A board
    /// that isn't on screen is read again once it is, and one that's being
    /// read is read once more.
    @Test(arguments: ["run.completed", "approval.resolved"])
    func aCardIsReadAgainWhenItMayStandOtherwise(kind: String) async throws {
        let world = try await World.open()
        let store = try world.acme
        let shop = Need.board(project: "shop")
        store.show([shop, .card(83)])
        await store.settled()
        store.show([.card(83)])
        #expect(try await world.happen(kind, "x:1").filter { $0.contains(".show") } == ["card.show acme"])
        store.show([shop])
        await store.settled()
        #expect(world.link.asked() == ["board.show acme shop"], "not a minute old, and yet")

        world.link.hold(.boardShow)
        store.retry([shop])
        try await world.until { world.link.isHolding }
        store.show([.bots])
        world.link.happen(EventRecord(seq: 990, factory: "acme", kind: kind, subject: "x:1"))
        try await world.until { store.lastSeq == 990 }
        world.link.letGo()
        await store.settled()
        #expect(world.link.asked().count { $0 == "board.show acme shop" } == 2)
    }

    @Test func aFactoryThatIsntShownReadsItsCardsOnceItIs() async throws {
        let world = try await World.open()
        let store = try world.acme
        store.show([.board(project: "shop")])
        await store.settled()
        world.session.choose("notes-app")
        await world.session.settled()
        #expect(try await world.happen("run.completed", "run:151") == [])
        world.session.choose("acme")
        await world.session.settled()
        #expect(world.link.asked().contains("board.show acme shop"))
    }

    @Test func factoryRecoveryRestoresWritesWithoutReconnectingTheMac() async throws {
        let world = try await World.open()
        let store = try world.acme
        let editor = store.editModels()
        world.link.answer(.factoryList, "[{\"id\":\"acme\",\"name\":\"acme\",\"state\":\"degraded\",\"problem\":\"Invalid bot configuration\"}]")
        _ = try await world.happen("factory.loaded", "factory")
        #expect(world.session.macConnected)
        #expect(!store.isConnected)
        #expect(!editor.connected)
        #expect(world.session.shownFactory?.problem == "Invalid bot configuration")
        world.link.answer(.factoryList, "[{\"id\":\"acme\",\"name\":\"acme\",\"state\":\"ok\"}]")
        let asked = try await world.happen("factory.loaded", "factory")
        #expect(store.isConnected)
        #expect(editor.connected)
        #expect(world.session.shownFactory?.problem == nil)
        #expect(asked.contains { $0.hasPrefix("session.subscribe acme") })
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
        #expect(
            try await world.happen("card.moved", "card:40") == ["project.list acme", "run.list acme"])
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
        #expect(!store.hasNews(in: "@mobile"))
        try await world.happen("message.posted", "channel:@mobile")
        #expect(store.hasNews(in: "@mobile"))
        #expect(!store.hasNews(in: "all"))
        store.opened(.bot("mobile"))
        #expect(!store.hasNews(in: "@mobile"))
        try await world.happen("message.posted", "channel:@mobile")
        #expect(store.hasNews(in: "@mobile"))
        #expect(!store.hasNewsInFactorysChat)
    }

    /// What names the lead by its id is the factory's chat's too.
    @Test(arguments: ["all", "@lead"])
    func theFactorysChatHasNewsHoweverItsNamed(place: String) async throws {
        let world = try await World.open()
        let store = try world.acme
        try await world.happen("message.posted", "channel:\(place)")
        #expect(store.hasNewsInFactorysChat)
        store.opened(.lead)
        #expect(!store.hasNewsInFactorysChat)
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

    /// The Mac did answer, so that isn't what's said.
    @Test func anAnswerTheAppCantReadIsSaidToBeThat() async throws {
        let world = try await World.open()
        let store = try world.acme
        world.link.answer(.botList, #"[{"id": 7}]"#)
        store.retry([.bots])
        await store.settled()
        #expect(store.bots.problem == "This app can't read what your Mac answered.")
        #expect(store.bots.value?.count == 6)
    }

    @Test func aCardsTitleComesWithItsRunOrItsBoard() async throws {
        let world = try await World.open()
        let store = try world.acme
        #expect(store.title(ofCard: 40) == "Apple Pay on the web")
        #expect(world.link.asked() == [], "no board was read for it")
        #expect(store.title(ofCard: 88) == nil, "nothing ran on it")
        let shop: Set<Need> = [.boards, .board(project: "shop")]
        store.show(shop)
        await store.settled()
        #expect(world.link.asked().sorted() == ["board.list acme", "board.show acme shop"])
        #expect(store[board: "shop"].value?.cards.count == 40)
        #expect(store.title(ofCard: 88) == "Tax rates for 2026")
        store.show(shop)
        await store.settled()
        #expect(world.link.asked() == [], "it has them")
    }

    @Test func aProjectsNewestMessagesAreItsOwn() async throws {
        let world = try await World.open()
        let store = try world.acme
        store.show([.newest(in: "shop"), .newest(in: "mobile till")])
        await store.settled()
        #expect(
            world.link.asked().sorted()
                == ["channel.history acme mobile till", "channel.history acme shop"])
        #expect(store[newest: "shop"].value?.count == 5)
        #expect(store[newest: "mobile till"].value == [], "nothing was said there")
        #expect(store[newest: "checkout"].value == nil, "nobody asked")
        world.link.fail(.channelHistory, .refused(RpcError(code: 3, message: "not now")))
        store.retry([.newest(in: "shop")])
        await store.settled()
        #expect(store[newest: "shop"].problem == "not now")
        #expect(store[newest: "shop"].value?.count == 5, "what was there stays")
    }

    @Test func projectsStandAsTheMacHasThem() async throws {
        let store = try await World.open().acme
        #expect(
            store.busyProjects.map(\.name) == ["shop", "checkout", "mobile till"],
            "the main one, then the newest")
        #expect(
            store.quietProjects.map(\.name)
                == ["csv import", "checkout retry", "new shop page", "invoice pdf"],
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
        #expect(all == 44)
    }

    @Test func aBotsRunAndItsAskAreFound() async throws {
        let store = try await World.open().acme
        let bots = try #require(store.bots.value)
        #expect(bots.map { store.run(of: $0)?.number } == [nil, 151, 152, 149, nil, 150])
        #expect(bots.map { store.ask(of: $0)?.id } == [nil, nil, nil, 41, nil, 43])
    }

    /// Whether what you write is read at once or once its run ends. The run
    /// you just started isn't another one.
    @Test func aBotIsBusyWithAnotherRun() async throws {
        let store = try await World.open().acme
        let its = try #require(store.runs.value?.first { $0.number == 151 })
        #expect(store.isBusy("backend-developer", but: "new"))
        #expect(!store.isBusy("backend-developer", but: its.id))
        #expect(!store.isBusy("code-reviewer", but: "new"))
    }

    @Test func aBotsCardsAreThoseOfTheProjectsAtWork() async throws {
        let store = try await World.open().acme
        store.show(store.busyBoards)
        await store.settled()
        #expect(store.cards(for: "mobile").map(\.number).sorted() == [44, 45, 58, 72, 86, 90])
        #expect(store.cards(for: "lead") == [])
    }
}

/// The whole Mac's: no factory has them.
@MainActor
@Suite struct Limits {
    @Test func theyAreReadOnceForTheMac() async throws {
        let world = try await World.open()
        async let one: Void = world.session.readLimits()
        async let other: Void = world.session.readLimits()
        _ = await (one, other)
        #expect(world.link.asked() == ["usage.limits", "settings.get"])
        #expect(world.session.limits.value?.goesOn == true)
        let name = { world.session.limits.value?.limits.providers.first?.name }
        #expect(name() == "Claude")
        world.session.choose("notes-app")
        await world.session.settled()
        #expect(name() == "Claude", "in every factory")
    }

    /// Nobody knows then what goes on after one, and nothing is said of it.
    @Test func withoutTheSettingTheyStillShow() async throws {
        let world = try await World.open()
        world.link.fail(.settingsGet, .refused(RpcError(code: 1, message: "no")))
        await world.session.readLimits()
        #expect(world.session.limits.value != nil && world.session.limits.problem == nil)
        #expect(world.session.limits.value?.goesOn == nil)
    }

    @Test func aReadThatFailsLeavesThoseBefore() async throws {
        let world = try await World.open()
        await world.session.readLimits()
        world.link.fail(.usageLimits, .refused(RpcError(code: 1, message: "the disk is full")))
        await world.session.readLimits()
        #expect(world.session.limits.problem == "the disk is full")
        #expect(world.session.limits.value != nil)
        world.link.fail(.usageLimits, nil)
        await world.session.readLimits()
        #expect(world.session.limits.problem == nil)
        world.link.lose(.macAway)
        try await world.until { !world.session.isOpen }
        _ = world.link.asked()
        await world.session.readLimits()
        #expect(world.link.asked() == [] && world.session.limits.problem == nil)
    }

    /// Neither waits for the other, and the list is back once both are read.
    @Test func pullingDownReadsThemWithTheRest() async throws {
        let world = try await World.open()
        world.link.hold(.usageLimits)
        var isBack = false
        let pull = Task {
            await world.session.pull([.usage], alsoReads: world.session.readLimits)
            isBack = true
        }
        try await world.until { world.link.isHolding }
        try await world.until { (try? world.acme.usage.value) != nil }
        #expect(!isBack)
        world.link.letGo()
        await pull.value
        #expect(world.session.limits.value != nil)
    }

    /// A screen that leaves takes no read with it.
    @Test func aScreenThatLeavesDoesntFailTheRead() async throws {
        let world = try await World.open()
        world.link.hold(.usageLimits)
        let screen = Task { await world.session.readLimits() }
        try await world.until { world.link.isHolding }
        screen.cancel()
        world.link.letGo()
        await world.session.settled()
        #expect(world.session.limits.value != nil && world.session.limits.problem == nil)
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
        #expect(world.session.waitsElsewhere, "acme's three")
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
