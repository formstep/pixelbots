import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeWire

/// Leaving the app waits a moment for the answers to what was sent
/// (docs/spec-ios.md §10.4).
@MainActor
@Suite(.timeLimit(.minutes(1))) struct LeavingTests {
    private func world(patience: Duration = .seconds(3)) async throws -> (World, FactoryStore) {
        let world = try await World.open(patience: patience)
        let store = try world.acme
        store.show([.runs, .chat(.lead)])
        await world.session.settled()
        _ = world.link.asked()
        return (world, store)
    }

    @Test func withNothingUnderWayItsClosedAtOnce() async throws {
        let (world, _) = try await world()
        world.session.leave()
        #expect(world.link.closes == 1)
        await world.session.hasLeft()
        #expect(!world.session.isOpen)
    }

    @Test func itWaitsForTheAnswerAndThenCloses() async throws {
        let (world, store) = try await world()
        world.link.hold(.channelPost)
        let sending = Task { await store.send("Go", to: .lead) }
        try await world.until { world.link.isHolding }
        world.session.leave()
        try await Task.sleep(for: .milliseconds(50))
        #expect(world.link.closes == 0)
        world.link.letGo()
        guard case .posted = await sending.value else { throw LinkError.noAnswer }
        await world.session.hasLeft()
        #expect(world.link.closes == 1 && !world.session.isOpen)
        #expect(store.chat(.lead).outgoing == [])
    }

    @Test func itWaitsForSoLongAndNoLonger() async throws {
        let (world, store) = try await world(patience: .milliseconds(100))
        world.link.hold(.channelPost)
        Task { await store.send("Go", to: .lead) }
        try await world.until { world.link.isHolding }
        let begun = ContinuousClock.now
        world.session.leave()
        await world.session.hasLeft()
        #expect(world.link.closes == 1)
        #expect(begun.duration(to: .now) >= .milliseconds(100))
        world.link.letGo()
    }

    /// What was written after it stays for the next time.
    @Test func meanwhileNothingNewIsSentNorRead() async throws {
        let (world, store) = try await world()
        world.link.hold(.channelPost)
        let first = Task { await store.send("one", to: .lead) }
        try await world.until { world.link.isHolding }
        let second = Task { await store.send("two", to: .lead) }
        try await world.until { store.chat(.lead).outgoing.count == 2 }
        _ = world.link.asked()
        world.session.leave()
        #expect(await store.send("three", to: .lead) == .held)
        let run = try #require(store.runs(in: .card(86)).first { $0.isActive })
        #expect(await store.stop(run) == nil)
        world.link.happen(EventRecord(seq: 990, factory: "acme", kind: "run.started", subject: "run:9"))
        world.link.letGo()
        _ = await first.value
        #expect(await second.value == .held)
        await world.session.hasLeft()
        #expect(world.link.asked() == [])
        #expect(store.chat(.lead).outgoing.map(\.state) == [.held, .held])
        #expect(store.lastSeq != 990, "it's replayed once you're back")
    }

    /// The stores were told that the Mac is gone, so it's connected anew.
    @Test func comingBackMeanwhileConnectsAgain() async throws {
        let (world, store) = try await world()
        world.link.hold(.channelPost)
        let sending = Task { await store.send("Go", to: .lead) }
        try await world.until { world.link.isHolding }
        world.session.leave()
        world.session.comeBack()
        #expect(world.link.closes == 1 && world.link.connects == 2)
        try await world.until { !world.session.isOpen }
        world.link.letGo()
        _ = await sending.value
        try await world.connect()
        #expect(store.isConnected && world.link.closes == 1, "the wait before closes nothing more")
    }

    /// A stop and an answer change something as well.
    @Test func itWaitsForAStopToo() async throws {
        let (world, store) = try await world()
        let run = try #require(store.runs(in: .card(86)).first { $0.isActive })
        world.link.hold(.runCancel)
        let stopping = Task { await store.stop(run) }
        try await world.until { world.link.isHolding }
        world.session.leave()
        #expect(world.link.closes == 0)
        world.link.letGo()
        _ = await stopping.value
        #expect(world.link.closes == 1)
    }
}
