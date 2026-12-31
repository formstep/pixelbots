import AskSamples
import Foundation
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeWire

/// The one ask a phone answers without a signature, and that no other is
/// answered that way (docs/spec-ios.md §10.3, docs/spec-relay.md §5.4).
@MainActor
@Suite(.timeLimit(.minutes(1))) struct DismissingTests {
    private static let mention =
        #"{"kind": "mention", "bot": "qa", "channel": "shop", "run": 5, "text": "@you look"}"#

    private static func list(_ asks: String...) -> String {
        let all = asks.enumerated().map { at, ask in
            """
            {"id": \(at + 1), "status": "pending", "run": null, "requested_by": "qa", "answer": null,
             "channel": "shop", "ask": \(ask), "created_at_ms": 1798109000000}
            """
        }
        return "[\(all.joined(separator: ","))]"
    }

    private func world(
        _ ask: String = mention, writesOnce: Bool = true
    ) async throws -> (World, FactoryStore) {
        let world = World(writesOnce: writesOnce)
        world.link.answer(.approvalList, Self.list(ask))
        world.link.answer(.approvalResolve, "{}")
        world.session.start()
        try await world.connect()
        let store = try world.acme
        store.show([.asks])
        await world.session.settled()
        try #require(store.asks.value?.count == 1)
        _ = (world.link.asked(), world.link.requests())
        return (world, store)
    }

    private func answered(_ world: World) -> [String] {
        world.link.asked().filter { $0.hasPrefix("approval.resolve") }
    }

    private func isAway(_ world: World) async throws {
        world.link.lose(.macAway)
        try await world.until { !world.session.isOpen }
    }

    // MARK: What it takes

    @Test(arguments: [AnswerParams.Answer.once, .deny])
    func aMentionIsAnsweredAndGoes(answer: AnswerParams.Answer) async throws {
        let (world, store) = try await world()
        world.link.answer(.approvalList, "[]")
        await store.answer(mention: 1, answer)
        let sent = try Wire.decode(
            AnswerParams.self, from: try #require(world.link.last(.approvalResolve)))
        #expect(sent.factory == "acme" && sent.id == 1 && sent.answer == answer)
        #expect(store.dismissal(of: 1)?.isGoing(isAway: false) == true, "until the list says it's gone")
        await world.session.settled()
        #expect(store.asks.value?.isEmpty == true && store.dismissal(of: 1) == nil)
    }

    @Test func oneTapIsOneAnswer() async throws {
        let (world, store) = try await world()
        world.link.hold(.approvalResolve)
        let first = Task { await store.answer(mention: 1, .once) }
        try await world.until { world.link.isHolding }
        await store.answer(mention: 1, .deny)
        #expect(store.dismissal(of: 1)?.answer == .once)
        world.link.letGo()
        await first.value
        #expect(answered(world).count == 1)
    }

    // MARK: What it refuses

    /// Every kind there is but a mention, and none of them is sent.
    @Test(arguments: Asks.all.keys.filter { $0 != "mention" }.sorted())
    func noOtherAskIsAnswered(kind: String) async throws {
        for ask in try #require(Asks.all[kind]) {
            let (world, store) = try await world(ask)
            for answer in [AnswerParams.Answer.once, .deny] {
                await store.answer(mention: 1, answer)
            }
            #expect(answered(world) == [] && store.dismissal(of: 1) == nil, "\(ask)")
        }
    }

    @Test func aKindItDoesntKnowIsntAnswered() async throws {
        let (world, store) = try await world(#"{"kind": "oracle", "text": "@you"}"#)
        await store.answer(mention: 1, .once)
        #expect(answered(world) == [])
    }

    /// You'd answer what you weren't shown.
    @Test func aMentionThatHoldsMoreIsntAnswered() async throws {
        let more = Self.mention.replacing(#""run": 5"#, with: #""run": 5, "surprise": 1"#)
        let (world, store) = try await world(more)
        await store.answer(mention: 1, .once)
        #expect(answered(world) == [])
    }

    @Test func oneThatIsntThereIsntAnswered() async throws {
        let (world, store) = try await world()
        await store.answer(mention: 2, .once)
        #expect(answered(world) == [])
    }

    /// It's never held: by the time it goes you may think otherwise.
    @Test func withoutTheMacNothingIsAnsweredNorKept() async throws {
        let (world, store) = try await world()
        try await isAway(world)
        await store.answer(mention: 1, .once)
        #expect(store.dismissal(of: 1) == nil)
        try await world.connect()
        #expect(answered(world) == [])
    }

    // MARK: Without an answer

    @Test(arguments: [LinkError.cut, .notConnected])
    func oneThatWasCutGoesAgainByItsId(error: LinkError) async throws {
        let (world, store) = try await world()
        world.link.fail(.approvalResolve, error)
        await store.answer(mention: 1, .deny)
        #expect(store.dismissal(of: 1)?.isGoing(isAway: true) == true)
        try await isAway(world)
        world.link.fail(.approvalResolve, nil)
        world.pass(119)
        try await world.connect()
        try await world.until { store.dismissal(of: 1) == nil }
        let ids = world.link.requests()
        #expect(ids.count == 2 && ids[0] == ids[1])
        let sent = try Wire.decode(
            AnswerParams.self, from: try #require(world.link.last(.approvalResolve)))
        #expect(sent.answer == .deny)
    }

    /// Later you'd have forgotten it.
    @Test func afterTwoMinutesItSaysThatItDidntArrive() async throws {
        let (world, store) = try await world()
        world.link.fail(.approvalResolve, .cut)
        await store.answer(mention: 1, .once)
        try await isAway(world)
        world.link.fail(.approvalResolve, nil)
        _ = world.link.asked()
        world.pass(120)
        try await world.connect()
        try await world.until { store.dismissal(of: 1)?.failure != nil }
        #expect(store.dismissal(of: 1)?.failure == Dismissal.didntReach)
        #expect(answered(world) == [])
        // Another tap is another answer.
        await store.answer(mention: 1, .once)
        let ids = world.link.requests()
        #expect(ids.count == 2 && ids[0] != ids[1])
    }

    /// The Mac had it after all.
    @Test func oneThatIsGoneByThenSaysNothing() async throws {
        let (world, store) = try await world()
        world.link.fail(.approvalResolve, .cut)
        await store.answer(mention: 1, .once)
        try await isAway(world)
        world.link.answer(.approvalList, "[]")
        world.pass(120)
        try await world.connect()
        await world.session.settled()
        #expect(store.dismissal(of: 1) == nil)
    }

    /// The forged on this Mac could do it twice.
    @Test func onThisMacNothingGoesAgainByItself() async throws {
        let (world, store) = try await world(writesOnce: false)
        world.link.fail(.approvalResolve, .cut)
        await store.answer(mention: 1, .once)
        await world.session.settled()
        #expect(store.dismissal(of: 1)?.failure == Dismissal.didntReach)
        world.link.fail(.approvalResolve, nil)
        try await isAway(world)
        _ = world.link.asked()
        try await world.connect()
        #expect(answered(world) == [])
    }

    @Test func aRefusalIsInTheMacsWordsAndTheNextTapIsNew() async throws {
        let (world, store) = try await world()
        world.link.fail(
            .approvalResolve, .refused(RpcError(code: RpcError.conflict, message: "look first")))
        await store.answer(mention: 1, .once)
        await world.session.settled()
        #expect(store.dismissal(of: 1)?.failure == "look first")
        world.link.fail(.approvalResolve, nil)
        await store.answer(mention: 1, .once)
        #expect(store.dismissal(of: 1)?.failure == nil)
        let ids = world.link.requests()
        #expect(ids.count == 2 && ids[0] != ids[1])
    }

    /// Whether it was done isn't known: the same tap asks the same, and the
    /// other one something else.
    @Test func withoutAnAnswerTheSameTapHasTheSameId() async throws {
        let (world, store) = try await world()
        world.link.fail(.approvalResolve, .noAnswer)
        await store.answer(mention: 1, .once)
        #expect(store.dismissal(of: 1)?.failure == FactoryStore.noAnswer)
        await store.answer(mention: 1, .once)
        await store.answer(mention: 1, .deny)
        let ids = world.link.requests()
        #expect(ids.count == 3 && ids[0] == ids[1] && ids[1] != ids[2])
    }

    @Test func leavingTheAppWaitsForIt() async throws {
        let (world, store) = try await world()
        world.link.hold(.approvalResolve)
        let answering = Task { await store.answer(mention: 1, .once) }
        try await world.until { world.link.isHolding }
        world.session.leave()
        #expect(world.link.closes == 0)
        world.link.letGo()
        await answering.value
        #expect(world.link.closes == 1)
    }
}
