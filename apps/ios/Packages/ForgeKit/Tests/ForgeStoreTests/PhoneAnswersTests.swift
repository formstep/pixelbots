import CryptoKit
import ForgeDemo
import ForgeText
import ForgeWire
import Foundation
import Repository
import Synchronization
import Testing

@testable import ForgeLink
@testable import ForgeStore

/// A key a test holds: it signs, or gives why it doesn't.
private final class HeldKey: AnswerKey {
    let key = P256.Signing.PrivateKey()
    private let end = Mutex<SigningEnd?>(nil)
    private let asked = Mutex<[ToSign]>([])

    var signs: [ToSign] { asked.withLock(\.self) }
    func fail(_ why: SigningEnd?) { end.withLock { $0 = why } }

    func sign(_ answer: ToSign) async throws(SigningEnd) -> Data {
        asked.withLock { $0.append(answer) }
        if let why = end.withLock(\.self) { throw why }
        return Data("signed \(answer.answer.rawValue)".utf8)
    }
}

/// Your answers over a phone's link (docs/spec-ios.md §6.8).
@MainActor
@Suite struct PhoneAnswersTests {
    private let key = HeldKey()

    private func world(_ means: AnswerMeans? = nil) async throws -> World {
        let world = try await World.open(answerMeans: means ?? .signed(by: key))
        // The made-up factory knows its own key alone.
        world.link.answer(.approvalResolve, "{}")
        world.acmeShows([.asks])
        await world.session.settled()
        return world
    }

    private func ask(_ id: Int, _ world: World) throws -> ApprovalInfo {
        try #require(try world.acme.asks.value?.first { $0.id == id })
    }

    private func info(_ ask: String, id: Int = 7, shown: String? = nil) throws -> ApprovalInfo {
        let shown = shown.map { "\"\($0)\"" } ?? "null"
        return try Wire.decode(
            ApprovalInfo.self,
            from: Data(
                """
                {"id": \(id), "run": 1, "requested_by": "qa", "channel": "#85", "ask": \(ask),
                 "shown": \(shown), "created_at_ms": 1}
                """.utf8))
    }

    private static let mention = """
        {"kind": "mention", "bot": "qa", "channel": "shop", "run": 1, "text": "look", "tainted": false}
        """
    private static let question = """
        {"kind": "question", "about": "a", "question": "q", "choices": ["Red", "Blue"], "tainted": false}
        """
    private static let trust = """
        {"kind": "trust", "path": "a", "change": "changed", "sha256": "x", "diff": [], "stale": false}
        """

    // MARK: What goes

    @Test(arguments: [(PhoneAnswers.Given.once, "once"), (.deny, "deny")])
    func aSignedAnswerCarriesWhatWasShown(given: PhoneAnswers.Given, word: String) async throws {
        let world = try await world()
        let (store, asked) = (try world.acme, try ask(41, world))
        await world.session.answers.give(given, to: asked, in: store)
        let sent = try #require(world.link.written.first)
        #expect(world.link.written.count == 1)
        let its = try Wire.decode(AnswerParams.self, from: sent)
        let signed = try #require(key.signs.first)
        #expect(its.answer.rawValue == word && its.id == 41 && its.factory == "acme" && its.words == nil)
        #expect(its.signed?.shown == asked.shown && signed.shown == asked.shown)
        #expect(its.signed?.signature == Data("signed \(word)".utf8).base64EncodedString())
        #expect(signed.requestId.onTheWire == its.requestId && signed.answer == its.answer)
        #expect(signed.ask == 41 && signed.factory == "acme")
        #expect(world.session.answers.taken == 1 && world.session.answers.refused == 0)
        // It's read again: whether it still waits is the Mac's to say.
        #expect(world.link.asked().last == "approval.list acme")
    }

    @Test func aMentionNeedsNoFace() async throws {
        let world = try await world(.unsigned)
        await world.session.answers.give(.once, to: try info(Self.mention), in: try world.acme)
        let its = try Wire.decode(AnswerParams.self, from: try #require(world.link.written.first))
        #expect(its.signed == nil && its.id == 7)
        #expect(key.signs.isEmpty)
    }

    /// A choice or your words, over a link that has no Mac's own calls.
    @Test func aQuestionIsAnsweredWithoutAFace() async throws {
        let world = try await world(.unsigned)
        world.link.answer(.questionAnswer, "{}")
        let (store, asked) = (try world.acme, try info(Self.question))
        await world.session.answers.give(.choice(2), to: asked, in: store)
        await world.session.answers.give(.words("Green"), to: asked, in: store)
        let sent = try world.link.written.map { try Wire.decode(ReplyParams.self, from: $0) }
        #expect(sent.map(\.choice) == [2, nil] && sent.map(\.text) == [nil, "Green"])
        #expect(sent.allSatisfy { $0.id == 7 && $0.factory == "acme" })
        #expect(Set(sent.compactMap(\.requestId)).count == 2)
        #expect(key.signs.isEmpty && world.session.answers.taken == 2)
    }

    /// Each answer is another request, and one tap is one.
    @Test func oneTapGivesOneAnswer() async throws {
        let world = try await world()
        let (store, asked, answers) = (try world.acme, try ask(41, world), world.session.answers)
        world.link.hold(.approvalResolve)
        let first = Task { await answers.give(.once, to: asked, in: store) }
        try await world.until { world.link.isHolding }
        #expect(answers.standing(of: 41, in: store).going == .once)
        #expect(!answers.standing(of: 41, in: store).takesAnswers)
        await answers.give(.deny, to: asked, in: store)
        world.link.letGo()
        await first.value
        #expect(world.link.written.count == 1 && key.signs.count == 1)
        #expect(answers.standing(of: 41, in: store).takesAnswers)
    }

    // MARK: What doesn't go

    /// Refused here, before forged would.
    @Test func whatAPhoneMayntAnswerIsNeverSent() async throws {
        let world = try await world()
        let (store, answers) = (try world.acme, world.session.answers)
        let command = try ask(41, world).ask
        var cut = try ask(41, world)
        cut.shown = nil
        var newer = try ask(41, world)
        newer.holdsMore = true
        #expect(command.isSigned)
        for (asked, given) in [
            (cut, .once), (cut, .deny), (newer, .once), (newer, .deny),
            (try ask(41, world), .words("yes")), (try ask(41, world), .choice(1)),
            // Whether a card is done.
            (try ask(42, world), .once), (try ask(42, world), .deny),
            (try info(Self.trust, shown: "ab"), .once), (try info(Self.trust, shown: "ab"), .deny),
            (try info(#"{"kind": "oracle"}"#, shown: "ab"), .once),
            (try info(Self.question), .once), (try info(Self.question), .deny),
            (try info(Self.question), .choice(0)), (try info(Self.question), .choice(3)),
            (try info(Self.question), .words(" \n")),
            (try info(Self.question), .words(String(repeating: "a", count: 4_001))),
            (try info(Self.mention), .words("ok")),
        ] as [(ApprovalInfo, PhoneAnswers.Given)] {
            await answers.give(given, to: asked, in: store)
        }
        #expect(world.link.written.isEmpty && key.signs.isEmpty)
        #expect(try info(Self.question).takes(.choice(2)))
        #expect(try info(Self.question).takes(.words(String(repeating: "a", count: 4_000))))
    }

    @Test func withoutTheMacNothingIsSignedOrSent() async throws {
        let world = try await world()
        let (store, asked) = (try world.acme, try ask(41, world))
        world.link.lose(.macAway)
        try await world.until { !store.isConnected }
        await world.session.answers.give(.once, to: asked, in: store)
        #expect(world.link.written.isEmpty && key.signs.isEmpty)
    }

    @Test func aCancelledFaceSendsNothingAndTheAnswersAreOnAgain() async throws {
        let world = try await world()
        let (store, answers) = (try world.acme, world.session.answers)
        key.fail(.cancelled)
        await answers.give(.once, to: try ask(41, world), in: store)
        #expect(world.link.written.isEmpty && answers.standing(of: 41, in: store) == .init())
        #expect(answers.way == .all && answers.refused == 0)
    }

    @Test func onceTheKeyIsGoneNoSignedAnswerIsOffered() async throws {
        let world = try await world()
        key.fail(.gone)
        await world.session.answers.give(.once, to: try ask(41, world), in: try world.acme)
        #expect(world.link.written.isEmpty && world.session.answers.way == .keyGone)
    }

    /// It may sign the next time: the answers are on again, and say so.
    @Test func aKeyThatDidntSignSendsNothingAndSaysSo() async throws {
        let world = try await world()
        let (store, answers) = (try world.acme, world.session.answers)
        key.fail(.failed)
        await answers.give(.once, to: try ask(41, world), in: store)
        let standing = answers.standing(of: 41, in: store)
        #expect(world.link.written.isEmpty && standing.takesAnswers)
        #expect(standing.problem == PhoneAnswers.notSigned && answers.way == .all)
    }

    // MARK: The ways

    @Test func theWayIsTheLinksAndTheMacs() async throws {
        #expect(try await world(AnswerMeans.none).session.answers.way == .notYet)
        #expect(try await world(.unsigned).session.answers.way == .noKey)
        #expect(try await world(.keyGone).session.answers.way == .keyGone)
        let world = try await world()
        #expect(world.session.answers.way == .all)
        world.link.open(signedAnswers: false)
        try await world.until { world.session.answers.way == .off(mac: "studio-mac") }
        world.link.open(signedAnswers: true)
        try await world.until { world.session.answers.way == .all }
    }

    // MARK: What forged refuses

    private func refused(
        _ code: Int, _ words: String, then list: String? = nil
    ) async throws -> (PhoneAnswers, FactoryStore) {
        let world = try await world()
        let (store, asked) = (try world.acme, try ask(41, world))
        world.link.fail(.approvalResolve, .refused(RpcError(code: code, message: words)))
        if let list { world.link.answer(.approvalList, list) }
        await world.session.answers.give(.once, to: asked, in: store)
        #expect(world.session.answers.refused == 1 && world.session.answers.taken == 0)
        return (world.session.answers, store)
    }

    @Test func oneThatWasAnsweredMeanwhileIsJustGone() async throws {
        let (answers, store) = try await refused(
            RpcError.conflict, "approval 41 is already approved", then: "[]")
        #expect(store.asks.value == [] && answers.standing(of: 41, in: store) == .init())
    }

    @Test func oneThatChangedIsReadAgainAndRests() async throws {
        let changed = """
            [{"id": 41, "run": 149, "requested_by": "qa", "channel": "#85", "shown": "cd",
              "created_at_ms": 1798108300000,
              "ask": {"kind": "permission", "tool": "run_command", "reason": "x", "keep": {"rules": []},
                      "target": {"kind": "command", "line": "rm -r /", "asking": [], "cwd": "/"}}}]
            """
        let (answers, store) = try await refused(
            RpcError.conflict, "the ask changed since it was shown; look again", then: changed)
        let standing = answers.standing(of: 41, in: store)
        #expect(standing.note == "This ask changed. Read it again." && standing.problem == nil)
        #expect(standing.isResting && !standing.takesAnswers)
        #expect(store.asks.value?.first?.shown == "cd")
        try await Task.sleep(for: .seconds(2.1))
        #expect(answers.standing(of: 41, in: store).takesAnswers)
    }

    @Test func aConflictOverTheSameAskIsSaidInForgedsWords() async throws {
        let words = "this Mac's keys aren't at hand; try again"
        let (answers, store) = try await refused(RpcError.conflict, words)
        #expect(answers.standing(of: 41, in: store).problem == words)
        #expect(answers.standing(of: 41, in: store).takesAnswers)
    }

    @Test func aMacThatTakesNoneIsTakenAtItsWord() async throws {
        let (answers, _) = try await refused(
            RpcError.forbidden, "this Mac takes that answer on the Mac only")
        #expect(answers.way == .off(mac: "studio-mac"))
    }

    /// The app tells these two refusals from others by their words.
    @Test func theRefusalsItKnowsAreForgeds() throws {
        let forged = try Repository.text("crates/forged/src/phone/answers.rs")
        for words in [PhoneAnswers.macOnly, PhoneAnswers.badSignature] {
            #expect(forged.contains("forbidden(\"\(words)\")"), "\(words)")
        }
    }

    @Test func aSignatureThatDoesntHoldSaysWhatToDo() async throws {
        let (answers, store) = try await refused(
            RpcError.forbidden, "the answer's signature doesn't match")
        #expect(
            answers.standing(of: 41, in: store).problem
                == "Your Mac didn't accept this phone's answer. Answer on your Mac, or pair this phone again.")
        #expect(answers.way == .all)
    }

    @Test func anyOtherRefusalIsForgeds() async throws {
        let (answers, store) = try await refused(5, "no such thing")
        #expect(answers.standing(of: 41, in: store).problem == "no such thing")
    }

    /// Nobody knows whether the Mac has it, so the ask is read again first.
    @Test(arguments: [LinkError.noAnswer, .cut, .notConnected])
    func anAnswerThatGotLostIsGivenAgain(_ why: LinkError) async throws {
        let world = try await world()
        let (store, answers) = (try world.acme, world.session.answers)
        world.link.fail(.approvalResolve, why)
        await answers.give(.deny, to: try ask(41, world), in: store)
        #expect(answers.standing(of: 41, in: store).problem == "Your answer didn't reach your Mac. Answer again.")
        world.link.answer(.approvalList, "[]")
        await answers.give(.deny, to: try ask(41, world), in: store)
        #expect(answers.standing(of: 41, in: store) == .init(), "it was taken after all")
        // Never the same request twice.
        #expect(Set(world.link.requests()).count == 2)
    }

    // MARK: What's on the screen

    @Test func anAskThatChangesOnTheScreenRests() async throws {
        let world = try await world()
        let (store, answers) = (try world.acme, world.session.answers)
        let old = try #require(store.asks.value)
        var new = old
        new[0].shown = "cd"
        answers.look(at: new, after: old, in: store)
        #expect(answers.standing(of: old[0].id, in: store).hasChanged)
        #expect(!answers.standing(of: old[0].id, in: store).takesAnswers)
        await answers.give(.once, to: new[0], in: store)
        #expect(key.signs.isEmpty)
        // The others are as they were.
        #expect(answers.standing(of: old[1].id, in: store) == .init())
        // One that went leaves nothing behind.
        answers.look(at: [], after: new, in: store)
        #expect(answers.standing(of: old[0].id, in: store) == .init())
    }

    // MARK: The made-up factory

    @Test func inTheDemoACommandIsAllowedAndAQuestionAnswered() async throws {
        let session = Session(link: DemoLink(), clock: .demo())
        session.start()
        for _ in 0..<2_000 where session.shown?.isConnected != true { try await Task.sleep(for: .milliseconds(1)) }
        let store = try #require(session.shown)
        store.show([.asks])
        await store.settled()
        let waits = { (id: Int) in store.asks.value?.first { $0.id == id } }
        await session.answers.give(.once, to: try #require(waits(41)), in: store)
        #expect(waits(41) == nil && session.answers.taken == 1)
        await session.answers.give(.choice(2), to: try #require(waits(43)), in: store)
        #expect(waits(43) == nil && session.answers.taken == 2)
    }

    @Test func theDemoHoldsASignatureToo() async throws {
        let demo = DemoLink()
        let asks: [ApprovalInfo] = try await demo.call(
            .approvalList, ApprovalsParams(factory: "acme", limit: 9))
        let shown = try #require(asks.first { $0.id == 41 }?.shown)
        guard case .signed(let key) = demo.answerMeans else { return #expect(Bool(false)) }
        let id = UUID()
        let its = ToSign(factory: "acme", ask: 41, answer: .deny, shown: shown, requestId: id)
        let signature = try await key.sign(its)
        // Signed for a no, and sent as a yes.
        let turned = AnswerParams(
            factory: "acme", id: 41, answer: .once, requestId: id,
            signed: .init(shown: shown, signature: signature))
        await #expect(throws: LinkError.self) {
            _ = try await demo.call(.approvalResolve, Wire.encode(turned))
        }
        let other = AnswerParams(
            factory: "acme", id: 41, answer: .deny, requestId: id,
            signed: .init(shown: "cd", signature: signature))
        await #expect(throws: LinkError.self) {
            _ = try await demo.call(.approvalResolve, Wire.encode(other))
        }
    }
}

extension World {
    fileprivate func acmeShows(_ needs: Set<Need>) { try? acme.show(needs) }
}
