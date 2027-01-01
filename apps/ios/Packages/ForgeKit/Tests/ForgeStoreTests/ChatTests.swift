import ForgeDemo
import ForgeText
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeWire

private func message(
    _ seq: Int, run: String? = nil, reply: Int? = nil
) -> MessageInfo {
    MessageInfo(
        seq: seq, id: "m\(seq)", channel: "all", author: "lead", authorKind: .known(.bot),
        text: "\(seq)", tsMs: seq, runId: run, reply: reply)
}

private func piece(_ text: String, run: String = "r", reply: Int = 0) -> RunDelta {
    RunDelta(
        factory: "acme", run: 9, runId: run, reply: reply, bot: "lead", channel: "all", text: text)
}

@MainActor
@Suite struct Pages {
    @Test func whatsOlderComesBeforeWhatsThere() {
        let chat = ChatStore(.lead)
        #expect(!chat.isSettled)
        chat.take(newest: [message(5), message(9)], limit: 2)
        #expect(chat.isSettled && chat.hasOlder)
        chat.take(older: [message(3), message(5)], limit: 2)
        #expect(chat.messages.map(\.seq) == [3, 5, 9], "5 is there once")
        #expect(chat.hasOlder)
        chat.take(older: [message(2)], limit: 2)
        #expect(chat.messages.map(\.seq) == [2, 3, 5, 9])
        #expect(!chat.hasOlder)
    }

    @Test func anEmptyChatWasReadToo() {
        let chat = ChatStore(.lead)
        chat.take(newest: [], limit: 2)
        #expect(chat.isSettled && !chat.hasOlder)
    }

    @Test func whatWasReadStaysOnlyWhereTheNewestMeetsIt() {
        let chat = ChatStore(.lead)
        chat.take(newest: [message(1), message(2)], limit: 2)
        chat.take(older: [], limit: 2)
        chat.take(newest: [message(2), message(3)], limit: 2)
        #expect(chat.messages.map(\.seq) == [1, 2, 3])
        #expect(!chat.hasOlder)
        chat.take(newest: [message(8), message(9)], limit: 2)
        #expect(chat.messages.map(\.seq) == [8, 9], "4 to 7 are missing")
        #expect(chat.hasOlder)
    }

    @Test func aPlaceIsAChat() {
        for (place, talk) in [
            ("all", Talk.lead), ("#62", .card(62)), ("@qa", .bot("qa")), ("shop", .project("shop")),
        ] {
            #expect(Talk(place: place, .unknown) == talk)
        }
    }
}

@MainActor
@Suite struct Replies {
    @Test func aReplyGrowsUntilItsMessageComes() {
        let chat = ChatStore(.lead)
        #expect(chat.take(piece("One ")))
        #expect(!chat.take(piece("two")))
        #expect(chat.take(piece("Next", reply: 1)))
        #expect(chat.replies.map(\.text) == ["One two", "Next"])
        chat.take(newest: [message(5, run: "r", reply: 0)], limit: 50)
        #expect(chat.replies.map(\.text) == ["Next"])
        #expect(!chat.take(piece("late")), "a piece after its message is dropped")
        #expect(chat.replies.count == 1)
    }

    /// Nothing moves under your eyes, whatever comes in between.
    @Test func aReplyStaysWhereItBegan() {
        let order = { (chat: ChatStore) in
            chatLines(
                chat.words, runs: [], waiting: [], foldsRuns: false,
                at: Moment(.init(timeIntervalSince1970: 0), calendar: .init(identifier: .gregorian))
            ).map(\.id).filter { !$0.hasPrefix("day") }
        }
        let chat = ChatStore(.lead)
        // It began before anything was read: after all that is.
        _ = chat.take(piece("One "))
        chat.take(newest: [message(1), message(2)], limit: 50)
        #expect(order(chat) == ["m1", "m2", "r/0"])
        chat.take(newest: [message(1), message(2), message(3)], limit: 50)
        #expect(order(chat) == ["m1", "m2", "r/0", "m3"])
        _ = chat.take(piece("Next", run: "s"))
        #expect(order(chat) == ["m1", "m2", "r/0", "m3", "s/0"])
        let all = [message(1), message(2), message(3), message(4, run: "r", reply: 0)]
        chat.take(newest: all, limit: 50)
        #expect(order(chat) == ["m1", "m2", "r/0", "m3", "s/0"], "a message now, in its place")
    }

    @Test func whatAStoppedRunHadWrittenStaysAndTheRestGoes() {
        for (status, left) in [(RunStatus.completed, 0), (.cancelled, 1)] {
            let chat = ChatStore(.lead)
            _ = chat.take(piece("One "))
            var run = RunSummary(
                number: 9, bot: "lead", channel: "all", status: .known(status),
                standing: .other("x"), createdAtMs: 0, updatedAtMs: 0)
            run.id = "r"
            chat.forget([run])
            #expect(chat.replies.count == 1, "not until the chat was read again")
            chat.ending = ["r"]
            chat.forget([run])
            #expect(chat.replies.count == left, "\(status)")
        }
    }
}

@MainActor
@Suite struct Writing {
    private func world(
        on talk: Talk = .lead, writesOnce: Bool = true
    ) async throws -> (World, FactoryStore) {
        let world = try await World.open(writesOnce: writesOnce)
        let store = try world.acme
        store.show([.runs, .chat(talk)])
        await world.session.settled()
        _ = world.link.asked()
        return (world, store)
    }

    @Test func theFactorysChatIsReadFromItsOnePlace() async throws {
        let world = try await World.open()
        try world.acme.show([.chat(.lead)])
        await world.session.settled()
        #expect(world.link.asked() == ["channel.history acme all"])
        #expect(try world.acme.chat(.lead).messages.count == 4)
    }

    @Test func aMessageThatsTakenIsInTheChatAtOnce() async throws {
        let (world, store) = try await world()
        let sent = await store.send("Build a search", to: .lead)
        guard case .posted(let result) = sent else { throw LinkError.noAnswer }
        #expect(result.runs.map(\.bot) == ["lead"])
        #expect(store.chat(.lead).messages.last?.text == "Build a search")
        #expect(store.chat(.lead).outgoing == [])
        #expect(world.link.asked() == ["channel.post acme all"])
    }

    @Test func messagesGoInTheOrderTheyWereWritten() async throws {
        let (world, store) = try await world()
        world.link.hold(.channelPost)
        async let first = store.send("one", to: .lead)
        try await world.until { world.link.isHolding }
        async let second = store.send("two", to: .lead)
        try await world.until { store.chat(.lead).outgoing.count == 2 }
        #expect(world.link.asked() == ["channel.post acme all"], "two waits for one")
        world.link.letGo()
        _ = await (first, second)
        #expect(store.chat(.lead).messages.suffix(2).map(\.text) == ["one", "two"])
    }

    @Test func aRefusedMessageStaysWithTheMacsWords() async throws {
        let (world, store) = try await world()
        world.link.fail(.channelPost, .refused(RpcError(code: 3, message: "not now")))
        #expect(await store.send("Go", to: .lead) == .refused("not now"))
        let chat = store.chat(.lead)
        #expect(chat.outgoing.map(\.state) == [.refused("not now")])
        world.link.fail(.channelPost, nil)
        let id = try #require(chat.outgoing.first?.id)
        _ = await store.sendAgain(id, in: .lead)
        #expect(chat.outgoing == [])
        // A page has its words back instead.
        world.link.fail(.channelPost, .refused(RpcError(code: 3, message: "not now")))
        _ = await store.send("Go", to: .lead, fromPage: true)
        #expect(chat.outgoing == [])
    }

    /// The Mac does it once by its id, so a second try is no second message.
    /// You needn't look at the chat.
    @Test(arguments: [LinkError.noAnswer, .unreadable, .cut])
    func aMessageWithoutAnAnswerGoesAgainWithItsId(error: LinkError) async throws {
        let (world, store) = try await world()
        world.link.fail(.channelPost, error)
        #expect(await store.send("Go", to: .lead) == .unconfirmed)
        world.link.fail(.channelPost, nil)
        store.show([.runs])
        world.pass(9 * 60)
        world.link.lose(.macAway)
        try await world.until { !world.session.isOpen }
        try await world.connect()
        try await world.until { store.chat(.lead).outgoing.isEmpty }
        let posts = world.link.requests()
        #expect(posts.count == 2 && posts[0] == posts[1])
    }

    /// Later it would surprise.
    @Test func aMessageThatWasntConfirmedForLongWaitsForYou() async throws {
        let (world, store) = try await world()
        world.link.fail(.channelPost, .cut)
        _ = await store.send("Go", to: .lead)
        world.link.fail(.channelPost, nil)
        world.pass(10 * 60)
        world.link.lose(.macAway)
        try await world.until { !world.session.isOpen }
        try await world.connect()
        #expect(store.chat(.lead).outgoing.map(\.state) == [.unconfirmed])
        #expect(world.link.requests().count == 1)
    }

    /// Once you've looked it's another message, or the Mac would refuse it
    /// for ever.
    @Test func oneTheMacStoppedInGetsANewIdWhenYouSendItAgain() async throws {
        let (world, store) = try await world()
        let why = "Pixelbots stopped or failed while it did this; look whether it was done before you send it again"
        world.link.fail(.channelPost, .refused(RpcError(code: RpcError.conflict, message: why)))
        #expect(await store.send("Go", to: .lead) == .refused(why))
        world.link.fail(.channelPost, nil)
        let id = try #require(store.chat(.lead).outgoing.first?.id)
        _ = await store.sendAgain(id, in: .lead)
        let posts = world.link.requests()
        #expect(posts.count == 2 && posts[0] != posts[1])
    }

    @Test func aMessageThatsTooLongSaysSo() async throws {
        let (world, store) = try await world()
        world.link.fail(.channelPost, .tooLong)
        #expect(await store.send("Go", to: .lead) == .refused("That's too long to send to your Mac."))
    }

    /// The forged on this Mac doesn't tell one try from another, so a second
    /// could be a second message.
    @Test(arguments: [LinkError.noAnswer, .unreadable, .cut])
    func aMessageWithoutAnAnswerIsNeverSentAgainByItselfOnThisMac(error: LinkError) async throws {
        let (world, store) = try await world(writesOnce: false)
        world.link.fail(.channelPost, error)
        #expect(await store.send("Go", to: .lead) == .unconfirmed)
        world.link.fail(.channelPost, nil)
        world.link.lose(.macAway)
        try await world.until { !world.session.isOpen }
        _ = world.link.asked()
        try await world.connect()
        #expect(!world.link.asked().contains("channel.post acme all"))
        let chat = store.chat(.lead)
        #expect(chat.outgoing.map(\.state) == [.unconfirmed])
        chat.delete(try #require(chat.outgoing.first?.id))
        #expect(chat.outgoing == [])
    }

    /// docs/spec-relay.md §5.5: the Mac does a write once by its id, which
    /// is 36 lower-case characters.
    @Test func aWriteThatsSentAgainKeepsItsId() async throws {
        let (world, store) = try await world()
        world.link.fail(.channelPost, .noAnswer)
        _ = await store.send("Go", to: .lead)
        let id = try #require(store.chat(.lead).outgoing.first?.id)
        world.link.fail(.channelPost, nil)
        _ = await store.sendAgain(id, in: .lead)
        _ = await store.send("Go", to: .lead)
        let posts = world.link.requests()
        #expect(posts.count == 3 && posts[0] == posts[1] && posts[1] != posts[2])

        let run = try #require(store.runs(in: .card(86)).first { $0.isActive })
        world.link.fail(.runCancel, .noAnswer)
        _ = await store.stop(run)
        world.link.fail(.runCancel, .refused(RpcError(code: 4, message: "not now")))
        _ = await store.stop(run)
        world.link.fail(.runCancel, nil)
        _ = await store.stop(run)
        let stops = world.link.requests()
        #expect(stops.count == 3 && stops[0] == stops[1], "the first had no answer")
        #expect(stops[1] != stops[2], "the second had one")
        let isOne = { (id: String) in id.wholeMatch(of: /[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}/) }
        #expect((posts + stops).allSatisfy { isOne($0) != nil }, "\(posts + stops)")
    }

    @Test(arguments: [true, false])
    func whatWasHeldGoesOnlyIfItsChatIsOnScreen(isOnScreen: Bool) async throws {
        let (world, store) = try await world()
        world.link.lose(.macAway)
        try await world.until { !world.session.isOpen }
        #expect(await store.send("Go", to: .lead) == .held)
        if !isOnScreen { store.show([.runs]) }
        _ = world.link.asked()
        try await world.connect()
        let chat = store.chat(.lead)
        if isOnScreen {
            try await world.until { chat.outgoing.isEmpty }
            #expect(chat.messages.last?.text == "Go")
        } else {
            #expect(chat.outgoing.map(\.state) == [.held])
            #expect(!world.link.asked().contains("channel.post acme all"))
        }
    }

    /// A factory remembers its own front page when you switch to another.
    /// Reaching the Mac or recovering that factory must not start its bots.
    @Test(arguments: [false, true], [false, true])
    func aHeldMessageNeedsTheShownFactory(reconnect: Bool, switchAway: Bool) async throws {
        let (world, store) = try await world()
        if reconnect {
            world.link.lose(.macAway)
            try await world.until { !world.session.isOpen }
        } else {
            world.link.answer(.factoryList, """
                [{"id":"acme","name":"acme","state":"degraded","problem":"Invalid config"},
                 {"id":"notes-app","name":"Notes","state":"ok"}]
                """)
            try await world.happen("factory.loaded", "factory")
        }
        try #require(!store.isConnected)
        try #require(await store.send("Go", to: .lead) == .held)
        if switchAway { world.session.choose("notes-app") }
        try #require(world.session.shown?.id == (switchAway ? "notes-app" : "acme"))
        _ = world.link.asked()
        let calls: [String]
        if reconnect {
            try await world.connect()
            calls = world.link.asked()
        } else {
            world.link.answer(.factoryList, """
                [{"id":"acme","name":"acme","state":"ok"},
                 {"id":"notes-app","name":"Notes","state":"ok"}]
                """)
            calls = try await world.happen("factory.loaded", "factory")
        }
        try #require(store.isConnected)
        let chat = store.chat(.lead)
        if switchAway {
            #expect(chat.outgoing.map(\.state) == [.held])
        } else {
            try await world.until { chat.outgoing.isEmpty }
            #expect(chat.messages.last?.text == "Go")
        }
        let posts = (calls + world.link.asked()).filter { $0.hasPrefix("channel.post ") }
        #expect(posts == (switchAway ? [] : ["channel.post acme all"]))
    }

    @Test func aRunIsStoppedOnlyWhileTheMacIsReached() async throws {
        let (world, store) = try await world()
        let run = try #require(store.runs(in: .card(86)).first { $0.isActive })
        world.link.lose(.macAway)
        try await world.until { !world.session.isOpen }
        #expect(await store.stop(run) == nil)
        #expect(world.link.asked() == [])
        #expect(store.chat(.card(86)).stopped == [:])
        try await world.connect()
        _ = world.link.asked()
        _ = await store.stop(run)
        #expect(world.link.asked() == ["run.cancel acme"])
        #expect(store.chat(.card(86)).stopped[run.id] != nil)
        world.link.fail(.runCancel, .refused(RpcError(code: 4, message: "it ended")))
        #expect(await store.stop(run) == "it ended")
    }

    @Test(arguments: ["{}", "null", "wrong id", "wrong number"])
    func anUnreadableStopKeepsTheRequestForRetry(reply: String) async throws {
        let (world, store) = try await world()
        let run = try #require(store.runs(in: .card(86)).first { $0.isActive })
        let number = reply == "wrong number" ? run.number + 1 : run.number
        let id = reply == "wrong id" ? "other" : run.id
        let other = """
            {"number":\(number),"id":"\(id)","bot":"developer","channel":"#86",
             "status":"cancelled","standing":"stopped","created_at_ms":0,"updated_at_ms":0}
            """
        world.link.answer(.runCancel, reply.hasPrefix("wrong") ? other : reply)
        for _ in 0..<2 {
            #expect(await store.stop(run) == "This app can't read what your Mac answered.")
            #expect(store.chat(.card(86)).stopped[run.id] == nil)
        }
        let requests = world.link.requests()
        #expect(requests.count == 2)
        #expect(Set(requests).count == 1)
    }

    @Test func whatABotDidIsBetweenItsMessages() async throws {
        let (world, store) = try await world(on: .card(85))
        store.want(.run(149))
        await world.session.settled()
        let chat = store.chat(.card(85))
        let said = try #require(chat.messages.last)
        #expect(
            store.steps(of: said, among: chat.messages).summed()
                == "read 2 files, ran 1 command, 1 failed")
        // A run's message in between that isn't here: it isn't known.
        var later = said
        later.reply = 3
        #expect(store.steps(of: later, among: [later]) == [])
        // Its next message is asked for with what it did.
        #expect(
            try await world.happen("message.posted", "channel:#85")
                == ["channel.history acme #85", "run.get acme"])
    }
}

/// The made-up factory answers, as the card asks.
@MainActor
@Test func theLeadAnswersPieceByPieceInTheMadeUpFactory() async throws {
    // Slow enough that the pieces are still seen while every other test runs.
    let session = Session(link: DemoLink(pace: .milliseconds(20)), clock: .demo(), grace: .zero)
    session.start()
    func until(_ isSo: () -> Bool) async throws {
        for _ in 0..<5_000 where !isSo() { try await Task.sleep(for: .milliseconds(1)) }
        try #require(isSo(), "it never came")
    }
    try await until { session.shown?.runs.value != nil }
    let store = try #require(session.shown)
    store.show([.runs, .chat(.lead)])
    await session.settled()
    let chat = store.chat(.lead)
    let before = chat.messages.count
    guard case .posted(let result) = await store.send("Semicolons, please", to: .lead),
        let run = result.runs.first
    else { throw LinkError.noAnswer }
    var lengths: Set<Int> = []
    try await until {
        if let reply = chat.replies.first(where: { $0.runId == run.id }) {
            store.want(.run(run.number))
            lengths.insert(reply.text.count)
        }
        return chat.messages.count == before + 2
    }
    #expect(lengths.count > 5, "it came in pieces")
    try await until { store.runs(in: .lead).first?.status == .known(.completed) }
    await session.settled()
    let answer = try #require(chat.messages.last)
    #expect(answer.text.contains("```rust"))
    #expect(
        store.steps(of: answer, among: chat.messages).summed()
            == "read 2 files, ran 1 command, 1 other step")
    #expect(!chat.replies.contains { $0.runId == run.id })
}
