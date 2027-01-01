import ForgeDemo
import ForgeLink
import ForgeWire
import Foundation
import Synchronization
import Testing

@testable import ForgeStore

/// The made-up factory, which keeps what it was asked to do or refuses it.
private final class AskedLink: DeskLink {
    private let demo = DemoLink()
    private let refusal: String?
    private let went = Mutex<[String]>([])

    init(refusing refusal: String? = nil) { self.refusal = refusal }

    var states: AsyncStream<LinkState> { demo.states }
    var notes: AsyncStream<Note> { demo.notes }
    var writes: [String] { went.withLock(\.self) }

    func connect() { demo.connect() }
    func close() { demo.close() }

    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        if method.isWrite { try note(method.rawValue, params) }
        return try await demo.call(method, params)
    }

    func call(_ method: DeskMethod, _ params: Data) async throws -> Data {
        if method.isWrite { try note(method.rawValue, params) }
        return try await demo.call(method, params)
    }

    private func note(_ method: String, _ params: Data) throws {
        let read = try JSONSerialization.jsonObject(with: params)
        let written = try JSONSerialization.data(withJSONObject: read, options: .sortedKeys)
        went.withLock { $0.append("\(method) \(String(decoding: written, as: UTF8.self))") }
        if let refusal { throw LinkError.refused(RpcError(code: 5, message: refusal)) }
    }
}

@MainActor
@Suite struct AnswersTests {
    @Test func eachAnswerGoesOnceAsItWasGiven() async {
        let link = AskedLink()
        let store = FactoryStore(id: "acme", link: link, clock: .demo())
        #expect(await store.answer(41, .once) == nil)
        #expect(await store.answer(41, .mac) == nil)
        #expect(await store.answer(41, .once, command: "ls") == nil)
        #expect(await store.answer(41, .deny, words: "use nextest") == nil)
        #expect(await store.answer(question: 43, choice: 2) == nil)
        #expect(await store.answer(question: 43, words: "neither") == nil)
        #expect(await store.write("New", proposal: 47) == nil)
        #expect(
            link.writes == [
                #"approval.resolve {"answer":"once","factory":"acme","id":41}"#,
                #"approval.resolve {"answer":"mac","factory":"acme","id":41}"#,
                #"approval.resolve {"answer":"once","command":"ls","factory":"acme","id":41}"#,
                #"approval.resolve {"answer":"deny","factory":"acme","id":41,"words":"use nextest"}"#,
                #"question.answer {"choice":2,"factory":"acme","id":43}"#,
                #"question.answer {"factory":"acme","id":43,"text":"neither"}"#,
                #"proposal.edit {"content":"New","factory":"acme","id":47}"#,
            ])
    }

    @Test func writingRefusesHeldButtonsOnEveryAskButStillSendsItsWords() async {
        let link = AskedLink()
        let store = FactoryStore(id: "acme", link: link, clock: .demo())
        let held = { await store.answer(question: 43, choice: 1) }
        store.answerInteraction.writing(true, on: 43)
        #expect(!store.answerInteraction.allows(.button, to: 43))
        #expect(!store.answerInteraction.allows(.button, to: 44))
        #expect(await held() != nil)
        #expect(await store.answer(question: 44, choice: 1) != nil)
        #expect(await store.answer(41, .once) != nil)
        #expect(await store.answer(question: 44, words: "elsewhere") != nil)
        #expect(link.writes.isEmpty)
        #expect(await store.answer(question: 43, words: "neither") == nil)
        #expect(link.writes.count == 1)
        store.answerInteraction.writing(false, on: 43)
        #expect(store.answerInteraction.allows(.button, to: 43))
        #expect(await held() == nil)
        #expect(link.writes.count == 2)
    }

    @Test func enlargingRefusesHeldAnswersAndClosingRestoresTheSameDraft() async {
        let link = AskedLink()
        let store = FactoryStore(id: "acme", link: link, clock: .demo())
        let held = { await store.answer(41, .once) }
        store.answerInteraction.writing(true, on: 43)
        store.answerInteraction.isEnlarged = true
        #expect(!store.answerInteraction.allows(.button, to: 41))
        #expect(!store.answerInteraction.allows(.words, to: 43))
        #expect(await held() != nil)
        #expect(await store.answer(question: 43, words: "keep this") != nil)
        #expect(link.writes.isEmpty)
        store.answerInteraction.isEnlarged = false
        #expect(!store.answerInteraction.allows(.button, to: 41))
        #expect(store.answerInteraction.allows(.words, to: 43))
        store.answerInteraction.writing(false, on: 43)
        #expect(await held() == nil)
        #expect(link.writes.count == 1)
    }

    @Test func aRunGoesOnAndARoutineStartsOnlyFromTheMac() async throws {
        let link = AskedLink()
        let store = FactoryStore(id: "acme", link: link, clock: .demo())
        store.show([.runs, .fires(of: "nightly-e2e")])
        await store.settled()
        #expect(store[fires: "nightly-e2e"].value?.count == 3)
        let run = try #require(store.runs.value?.first)
        #expect(await store.goOn(with: run) == nil)
        #expect(await store.start("nightly-e2e") == nil)
        #expect(
            link.writes == [
                #"run.resume {"factory":"acme","run":152}"#,
                #"routine.run_now {"factory":"acme","name":"nightly-e2e"}"#,
            ])
    }

    @Test func aCardIsHeldBackOnlyFromTheMac() async {
        let flow = CardWorkflowRun(number: 7, status: .known(.running))
        let hold = { (store: FactoryStore) in
            _ = await store.takeBack(card: 85)
            _ = await store.set(flow, of: 85, isPaused: true)
            _ = await store.set(flow, of: 85, isPaused: false)
        }
        let link = AskedLink()
        await hold(FactoryStore(id: "acme", link: link, clock: .demo()))
        #expect(
            link.writes == [
                #"card.take_back {"factory":"acme","number":85}"#,
                #"workflow.pause {"factory":"acme","number":7}"#,
                #"workflow.resume {"factory":"acme","number":7}"#,
            ])
        let phone = FakeLink()
        await hold(FactoryStore(id: "acme", link: phone, clock: .demo()))
        #expect(phone.asked() == [])
    }

    @Test func aPhoneNeitherGoesOnWithARunNorStartsARoutine() async throws {
        let run = try #require(await {
            let store = FactoryStore(id: "acme", link: AskedLink(), clock: .demo())
            store.show([.runs])
            await store.settled()
            return store.runs.value?.first
        }())
        let phone = FakeLink()
        let there = FactoryStore(id: "acme", link: phone, clock: .demo())
        _ = await there.goOn(with: run)
        _ = await there.start("nightly-e2e")
        #expect(phone.asked() == [])
    }

    @Test func whatForgedRefusesIsSaid() async {
        let link = AskedLink(refusing: "approval 41 is already approved")
        let store = FactoryStore(id: "acme", link: link, clock: .demo())
        #expect(await store.answer(41, .once) == "approval 41 is already approved")
    }

    @Test func anAnsweredOneIsGone() async {
        let store = FactoryStore(id: "acme", link: DemoLink(), clock: .demo())
        store.show([.asks])
        await store.settled()
        #expect(store.asks.value?.contains { $0.id == 41 } == true)
        _ = await store.answer(41, .once)
        await store.settled()
        #expect(store.asks.value?.contains { $0.id == 41 } == false)
    }

    /// It has no way to say more than a phone may, so nothing goes out.
    @Test(arguments: DeskAnswerParams.Answer.allCases)
    func overAPhonesLinkNoAnswerGoes(answer: DeskAnswerParams.Answer) async {
        let link = FakeLink()
        let store = FactoryStore(id: "acme", link: link, clock: .demo())
        let said = "This app can't do that from here."
        #expect(await store.answer(41, answer) == said)
        #expect(await store.answer(question: 43, choice: 1) == said)
        #expect(await store.answer(question: 43, words: "x") == said)
        #expect(await store.write("x", proposal: 47) == said)
        #expect(await store.proposal(47) == .failure(.noWay))
        #expect(link.asked() == [])
    }
}
