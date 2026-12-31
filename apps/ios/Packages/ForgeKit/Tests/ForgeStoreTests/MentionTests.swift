import AskSamples
import Foundation
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeWire

/// A mention, which a phone answers without its key, and what comes of an
/// answer that had no result (docs/spec-ios.md §6.5, §6.8, §10.3;
/// docs/spec-relay.md §5.4).
@MainActor
@Suite(.timeLimit(.minutes(1))) struct MentionTests {
    private static let mention =
        #"{"kind": "mention", "bot": "qa", "channel": "shop", "run": 5, "text": "@you look"}"#

    private static func list(_ ask: String) -> String {
        """
        [{"id": 1, "status": "pending", "run": null, "requested_by": "qa", "answer": null,
          "channel": "shop", "ask": \(ask), "shown": "ab", "created_at_ms": 1798109000000}]
        """
    }

    private func world(
        _ ask: String = mention, writesOnce: Bool = true, answerMeans: AnswerMeans = .unsigned
    ) async throws -> (World, FactoryStore) {
        let world = World(writesOnce: writesOnce, answerMeans: answerMeans)
        world.link.answer(.approvalList, Self.list(ask))
        world.link.answer(.approvalResolve, "{}")
        world.link.answer(.questionAnswer, "{}")
        world.session.start()
        try await world.connect()
        let store = try world.acme
        store.show([.asks])
        await world.session.settled()
        try #require(store.asks.value?.count == 1)
        _ = (world.link.asked(), world.link.requests())
        return (world, store)
    }

    private func give(_ answer: PhoneAnswers.Given, _ store: FactoryStore) async throws {
        await store.answers.give(answer, to: try #require(store.asks.value?.first), in: store)
    }

    private func standing(_ store: FactoryStore) -> PhoneAnswers.Standing {
        store.answers.standing(of: 1, in: store)
    }

    private func isAway(_ world: World) async throws {
        world.link.lose(.macAway)
        try await world.until { !world.session.isOpen }
    }

    // MARK: What goes

    @Test(arguments: [(PhoneAnswers.Given.once, AnswerParams.Answer.once), (.deny, .deny)])
    func aMentionIsAnsweredWithoutASignature(
        given: PhoneAnswers.Given, answer: AnswerParams.Answer
    ) async throws {
        let (world, store) = try await world()
        world.link.answer(.approvalList, "[]")
        try await give(given, store)
        let sent = try Wire.decode(AnswerParams.self, from: try #require(world.link.written.first))
        #expect(world.link.written.count == 1)
        #expect(sent.factory == "acme" && sent.id == 1 && sent.answer == answer && sent.signed == nil)
        #expect(store.asks.value?.isEmpty == true && standing(store) == .init())
    }

    // MARK: What doesn't

    private static let given: [PhoneAnswers.Given] = [.once, .deny, .choice(1), .words("yes")]

    /// Every kind there is but the two that need no key, whole as forged
    /// sends it.
    @Test(arguments: Asks.all.keys.filter { $0 != "mention" && $0 != "question" }.sorted())
    func withoutItsKeyNoOtherAskIsAnswered(kind: String) async throws {
        for ask in try #require(Asks.all[kind]) {
            let (world, store) = try await world(ask)
            for answer in Self.given { try await give(answer, store) }
            #expect(world.link.written.isEmpty && standing(store) == .init(), "\(ask)")
        }
    }

    @Test func overALinkThatBringsNoneNotEvenAMentionIsAnswered() async throws {
        for ask in [Self.mention, try #require(Asks.all["question"]?.first)] {
            let (world, store) = try await world(ask, answerMeans: .none)
            for answer in Self.given { try await give(answer, store) }
            #expect(world.link.written.isEmpty)
        }
    }

    /// You'd answer what you weren't shown.
    @Test func whatTheAppDoesntKnowIsntAnswered() async throws {
        let more = Self.mention.replacing(#""run": 5"#, with: #""run": 5, "surprise": 1"#)
        for ask in [more, #"{"kind": "oracle", "text": "@you"}"#] {
            let (world, store) = try await world(ask)
            for answer in Self.given { try await give(answer, store) }
            #expect(world.link.written.isEmpty, "\(ask)")
        }
    }

    /// It's never held: by the time it goes you may think otherwise.
    @Test func withoutTheMacNothingIsAnsweredNorKept() async throws {
        let (world, store) = try await world()
        try await isAway(world)
        try await give(.once, store)
        #expect(standing(store) == .init())
        try await world.connect()
        #expect(world.link.written.isEmpty)
    }

    // MARK: Without a result

    @Test(arguments: [LinkError.cut, .notConnected])
    func oneThatWasCutGoesAgainByItsId(error: LinkError) async throws {
        let (world, store) = try await world()
        world.link.fail(.approvalResolve, error)
        try await give(.deny, store)
        try await isAway(world)
        #expect(standing(store).going == .deny && standing(store).problem == nil)
        world.link.fail(.approvalResolve, nil)
        world.link.answer(.approvalList, "[]")
        world.pass(119)
        try await world.connect()
        try await world.until { standing(store) == .init() }
        // Read again, as JSON's names stand in no order.
        let sent = try world.link.written.map { try Wire.decode(AnswerParams.self, from: $0) }
        #expect(sent.count == 2)
        #expect(Set(sent.map(\.requestId)).count == 1 && sent.allSatisfy { $0.answer == .deny })
        #expect(store.answers.taken == 1 && store.answers.refused == 0)
    }

    /// Cut again and again it's still the same two minutes.
    @Test func afterTwoMinutesItSaysThatItDidntArrive() async throws {
        let (world, store) = try await world()
        world.link.fail(.approvalResolve, .cut)
        try await give(.once, store)
        try await isAway(world)
        world.pass(60)
        try await world.connect()
        try await world.until { world.link.written.count == 2 }
        try await isAway(world)
        world.link.fail(.approvalResolve, nil)
        world.pass(60)
        try await world.connect()
        try await world.until { standing(store).problem != nil }
        #expect(standing(store).problem == PhoneAnswers.lost && standing(store).takesAnswers)
        #expect(world.link.written.count == 2)
        // Another tap is another answer.
        try await give(.once, store)
        let ids = world.link.requests()
        #expect(ids.count == 3 && ids[0] == ids[1] && ids[1] != ids[2])
    }

    /// The Mac had it after all.
    @Test func oneThatIsGoneByThenSaysNothing() async throws {
        let (world, store) = try await world()
        world.link.fail(.approvalResolve, .cut)
        try await give(.once, store)
        try await isAway(world)
        world.link.answer(.approvalList, "[]")
        world.pass(120)
        try await world.connect()
        try await world.until { standing(store) == .init() }
        #expect(store.asks.value == [] && world.link.written.count == 1)
    }

    /// A Mac that tells no try from another could do it twice.
    @Test func whereAWriteIsntDoneOnceNothingGoesAgainByItself() async throws {
        let (world, store) = try await world(writesOnce: false)
        world.link.fail(.approvalResolve, .cut)
        try await give(.once, store)
        #expect(standing(store).problem == PhoneAnswers.lost)
        world.link.fail(.approvalResolve, nil)
        try await isAway(world)
        try await world.connect()
        #expect(world.link.written.count == 1)
    }

    @Test func aRefusalIsInTheMacsWords() async throws {
        let (world, store) = try await world()
        world.link.fail(.approvalResolve, .refused(RpcError(code: 5, message: "not now")))
        try await give(.once, store)
        #expect(standing(store).problem == "not now" && standing(store).takesAnswers)
        try await isAway(world)
        try await world.connect()
        #expect(world.link.written.count == 1, "it had its result")
    }

    @Test func leavingTheAppWaitsForIt() async throws {
        let (world, store) = try await world()
        world.link.hold(.approvalResolve)
        let answering = Task { try await give(.once, store) }
        try await world.until { world.link.isHolding }
        world.session.leave()
        #expect(world.link.closes == 0)
        world.link.letGo()
        try await answering.value
        #expect(world.link.closes == 1)
    }
}
