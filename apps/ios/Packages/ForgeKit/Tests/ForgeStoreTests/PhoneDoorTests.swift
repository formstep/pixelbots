import ForgeDemo
import ForgeWire
import Foundation
import Synchronization
import Testing

@testable import ForgeLink
@testable import ForgeStore

/// A forged that lets a phone in, in a test's hands.
private final class Doorkeeper: DeskLink {
    struct Hand {
        /// The relay whose pass it still needs.
        var needsPassFor: String?
        /// Whether starting, and whether a phone, lets you wait.
        var holdsStart = false
        var holdsPhone = false
        /// How the wait for a phone ends, if no phone asks.
        var waitEnds: String?
        var confirmEnds: String?
        var asked: [String] = []
    }
    let hand = Mutex(Hand())
    private let demo = DemoLink()

    var states: AsyncStream<LinkState> { demo.states }
    var notes: AsyncStream<Note> { demo.notes }
    let canSend = true
    var asked: [String] { hand.withLock(\.asked) }

    func connect() {}
    func close() {}
    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        throw LinkError.notConnected
    }

    func call(_ method: DeskMethod, _ params: Data) async throws -> Data {
        let given = try JSONSerialization.data(
            withJSONObject: JSONSerialization.jsonObject(with: params), options: .sortedKeys)
        hand.withLock { $0.asked.append("\(method.rawValue) \(String(decoding: given, as: UTF8.self))") }
        switch method {
        case .phonePairStart:
            while hand.withLock(\.holdsStart) { try? await Task.sleep(for: .milliseconds(5)) }
            let relay = hand.withLock { hand in
                defer { hand.needsPassFor = nil }
                return hand.needsPassFor
            }
            if let relay {
                let error = Data(
                    #"{"code":5,"message":"no pass is kept","data":{"needs_pass_for":"\#(relay)"}}"#.utf8)
                throw LinkError.refused(try Wire.decode(RpcError.self, from: error))
            }
            return Data(#"{"pairing":"1d","code":"FORGE1:x","expires_ms":1}"#.utf8)
        case .phonePairWait:
            while hand.withLock(\.holdsPhone) { try? await Task.sleep(for: .milliseconds(5)) }
            try refuse(hand.withLock(\.waitEnds))
            return Data(#"{"name":"iPhone 18","digits":"482913"}"#.utf8)
        case .phonePairConfirm:
            try refuse(hand.withLock(\.confirmEnds))
            let yes = String(decoding: given, as: UTF8.self).contains(#""yes":true"#)
            return Data((yes ? #"{"number":2}"# : #"{"number":null}"#).utf8)
        default: return Data("{}".utf8)
        }
    }

    private func refuse(_ why: String?) throws {
        if let why { throw LinkError.refused(RpcError(code: 5, message: why)) }
    }
}

/// Letting a phone in from the Mac app: nothing says yes but you, to the
/// digits on screen.
@MainActor
@Suite(.timeLimit(.minutes(1))) struct PhoneDoorTests {
    private let keeper = Doorkeeper()
    private let its = PairAsks(name: "iPhone 18", digits: "482913")

    private func until(_ isSo: () -> Bool) async throws {
        while !isSo() { try await Task.sleep(for: .milliseconds(5)) }
    }

    private func confirms() -> [String] {
        keeper.asked.filter { $0.hasPrefix("phone.pair.confirm") }
    }

    @Test func aPhoneIsLetInByYourYesAlone() async throws {
        let door = PhoneDoor(keeper, relay: "relay.example")
        keeper.hand.withLock { $0.holdsPhone = true }
        door.begin()
        try await until { door.stage == .shows(code: "FORGE1:x") }
        // Before anybody asks there's nothing to say yes to.
        door.answer(true)
        #expect(door.stage == .shows(code: "FORGE1:x"))
        keeper.hand.withLock { $0.holdsPhone = false }
        await door.settled()
        #expect(door.stage == .asks(its) && confirms().isEmpty)
        door.answer(true)
        // Twice is once.
        door.answer(true)
        await door.settled()
        #expect(door.stage == .paired(its))
        #expect(confirms() == [#"phone.pair.confirm {"pairing":"1d","yes":true}"#])
    }

    @Test func aNoLetsNobodyIn() async throws {
        let door = PhoneDoor(keeper, relay: "relay.example")
        door.begin()
        await door.settled()
        door.answer(false)
        await door.settled()
        #expect(door.stage == .refused)
        #expect(confirms() == [#"phone.pair.confirm {"pairing":"1d","yes":false}"#])
        // A yes afterwards comes too late.
        door.answer(true)
        #expect(door.stage == .refused && confirms().count == 1)
    }

    @Test func leavingSaysYesToNobody() async throws {
        let door = PhoneDoor(keeper, relay: "relay.example")
        door.begin()
        await door.settled()
        door.cancel()
        door.answer(true)
        try await until { keeper.asked.contains(#"phone.pair.cancel {"pairing":"1d"}"#) }
        #expect(confirms().isEmpty)
    }

    /// You left while forged was still opening it: it's closed once it's there.
    @Test func onePairingThatOpensTooLateIsClosed() async throws {
        keeper.hand.withLock { $0.holdsStart = true }
        let door = PhoneDoor(keeper, relay: "relay.example")
        door.begin()
        try await until { !keeper.asked.isEmpty }
        door.cancel()
        keeper.hand.withLock { $0.holdsStart = false }
        await door.settled()
        #expect(door.stage == .opening)
        #expect(keeper.asked.last == #"phone.pair.cancel {"pairing":"1d"}"#)
        #expect(!keeper.asked.contains { $0.hasPrefix("phone.pair.wait") })
    }

    @Test func aRelayAndItsPassAreAskedForOnce() async throws {
        let door = PhoneDoor(keeper, relay: nil)
        door.begin()
        #expect(door.stage == .needsRelay && keeper.asked.isEmpty)
        keeper.hand.withLock { $0.needsPassFor = "relay.example" }
        door.open(relay: "relay.example")
        await door.settled()
        #expect(door.stage == .needsPass(relay: "relay.example", why: "no pass is kept"))
        door.open(relay: "relay.example", pass: "secret")
        await door.settled()
        #expect(door.stage == .asks(its))
        #expect(
            keeper.asked.filter { $0.hasPrefix("phone.pair.start") } == [
                #"phone.pair.start {"relay":"relay.example"}"#,
                #"phone.pair.start {"pass":"secret","relay":"relay.example"}"#,
            ])
    }

    @Test func forgedsWordsSayWhyItEnded() async throws {
        keeper.hand.withLock { $0.waitEnds = "nobody asked in time" }
        let door = PhoneDoor(keeper, relay: "relay.example")
        door.begin()
        await door.settled()
        #expect(door.stage == .failed("nobody asked in time"))
        door.answer(true)
        #expect(confirms().isEmpty)
        keeper.hand.withLock { ($0.waitEnds, $0.confirmEnds) = (nil, "it didn't come back") }
        door.open()
        await door.settled()
        door.answer(true)
        await door.settled()
        #expect(door.stage == .failed("it didn't come back"))
    }

    /// From another Mac there's no way to let one in.
    @Test func aPhonesLinkHasNoDoor() {
        let link: any Link = DemoLink()
        #expect(FactoryStore(id: "acme", link: link, clock: .demo()).openDoor() != nil)
        struct Plain: Link {
            let states = AsyncStream<LinkState> { $0.finish() }
            let notes = AsyncStream<Note> { $0.finish() }
            let canSend = true
            func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data { params }
            func connect() {}
            func close() {}
        }
        #expect(FactoryStore(id: "acme", link: Plain(), clock: .demo()).openDoor() == nil)
    }

    @Test func noSecretIsPrinted() throws {
        let started = try Wire.decode(
            PairStarted.self, from: Data(#"{"pairing":"1d","code":"FORGE1:x","expires_ms":1}"#.utf8))
        #expect(!"\(started)".contains("FORGE1") && !"\(started)".contains("1d"))
        #expect(!"\(its)".contains("482913"))
    }
}
