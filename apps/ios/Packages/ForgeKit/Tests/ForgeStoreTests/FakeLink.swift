import ForgeDemo
import ForgeWire
import Foundation
import Synchronization
import Testing

@testable import ForgeLink
@testable import ForgeStore

/// The made-up factory with a hand on it: it writes down what's asked for,
/// and a test says when the connection comes and goes, what happens in the
/// factory, and which answer fails or is held back.
final class FakeLink: Link {
    let states: AsyncStream<LinkState>
    let notes: AsyncStream<Note>
    /// As the relay's link, or as the one to this Mac's forged.
    let writesOnce: Bool
    /// A phone's, once a test gives it some.
    let answerMeans: AnswerMeans
    private let state: AsyncStream<LinkState>.Continuation
    private let note: AsyncStream<Note>.Continuation
    private let demo = DemoLink()

    private struct Hand {
        var asked: [String] = []
        var requests: [String] = []
        var last: [ForgeWire.Method: Data] = [:]
        var connects = 0
        var closes = 0
        var errors: [ForgeWire.Method: LinkError] = [:]
        var answers: [ForgeWire.Method: String] = [:]
        var historyPages: [Int: String] = [:]
        var newest: Int?
        var most: [ForgeWire.Method: Int] = [:]
        var limits: [Int] = []
        var written: [Data] = []
        var held: ForgeWire.Method?
        var waiting: [CheckedContinuation<Void, Never>] = []
    }
    private let hand = Mutex(Hand())

    init(writesOnce: Bool = true, answerMeans: AnswerMeans = .none) {
        (self.writesOnce, self.answerMeans) = (writesOnce, answerMeans)
        (states, state) = AsyncStream.makeStream()
        (notes, note) = AsyncStream.makeStream()
    }

    func connect() {
        hand.withLock { $0.connects += 1 }
        state.yield(.connecting)
    }

    func close() {
        hand.withLock { $0.closes += 1 }
        state.yield(.closed(.left))
    }

    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        let json = try JSONSerialization.jsonObject(with: params) as? [String: Any]
        let line = Self.line(method, json)
        let request = json?["request_id"] as? String
        let error = hand.withLock { hand -> LinkError? in
            hand.asked.append(line)
            hand.last[method] = params
            hand.requests += [request].compactMap(\.self)
            if method.isWrite { hand.written.append(params) }
            if let most = hand.most[method], let limit = json?["limit"] as? Int {
                hand.limits.append(limit)
                if limit > most {
                    return LinkError.refused(
                        RpcError(code: 10, message: "the answer is too long for a phone; ask for less"))
                }
            }
            return hand.errors[method]
        }
        await withCheckedContinuation { continuation in
            let isHeld = hand.withLock { hand in
                guard hand.held == method else { return false }
                hand.waiting.append(continuation)
                return true
            }
            if !isHeld { continuation.resume() }
        }
        if let error { throw error }
        // Nobody waits for it any more.
        if Task.isCancelled { throw LinkError.noAnswer }
        if method == .channelHistory, let before = json?["before"] as? Int,
           let page = hand.withLock({ $0.historyPages[before] }) { return Data(page.utf8) }
        if let answer = hand.withLock({ $0.answers[method] }) { return Data(answer.utf8) }
        if method == .subscribe, let newest = hand.withLock(\.newest) {
            return try Wire.encode(SubscribeResult(factory: "acme", lastSeq: newest))
        }
        return try await demo.call(method, params)
    }

    /// `board.show acme shop`, `session.subscribe acme since 7 deltas`.
    private static func line(_ method: ForgeWire.Method, _ json: [String: Any]?) -> String {
        let words: [String?] = [
            method.rawValue, json?["factory"] as? String, json?["project"] as? String,
            json?["channel"] as? String,
            (json?["since_seq"] as? Int).map { "since \($0)" },
            json?["deltas"] as? Bool == true ? "deltas" : nil,
        ]
        return words.compactMap(\.self).joined(separator: " ")
    }

    // MARK: The test's side

    var connects: Int { hand.withLock(\.connects) }
    var closes: Int { hand.withLock(\.closes) }

    /// What was asked for since the last look, in the order it was.
    func asked() -> [String] {
        hand.withLock { hand in
            defer { hand.asked = [] }
            return hand.asked
        }
    }

    /// The ids of the writes since the last look, in the order they were.
    func requests() -> [String] {
        hand.withLock { hand in
            defer { hand.requests = [] }
            return hand.requests
        }
    }

    /// What it was last called with.
    func last(_ method: ForgeWire.Method) -> Data? { hand.withLock { $0.last[method] } }
    /// The params of every write there was.
    var written: [Data] { hand.withLock(\.written) }

    func fail(_ method: ForgeWire.Method, _ error: LinkError?) {
        hand.withLock { $0.errors[method] = error }
    }

    /// It answers with this JSON from now on.
    func answer(_ method: ForgeWire.Method, _ json: String) {
        hand.withLock { $0.answers[method] = json }
    }

    func history(before: Int, _ json: String) {
        hand.withLock { $0.historyPages[before] = json }
    }

    /// An answer with more than `most` of something is longer than a phone
    /// may be sent.
    func fits(_ most: Int, in method: ForgeWire.Method) {
        hand.withLock { $0.most[method] = most }
    }

    /// How many each call was for of those that `fits` speaks of.
    var limits: [Int] { hand.withLock(\.limits) }

    /// The newest event there is when it's subscribed next.
    func newest(_ seq: Int) {
        hand.withLock { $0.newest = seq }
    }

    func hold(_ method: ForgeWire.Method) {
        hand.withLock { $0.held = method }
    }

    func letGo() {
        let waiting = hand.withLock { hand in
            defer { (hand.held, hand.waiting) = (nil, []) }
            return hand.waiting
        }
        waiting.forEach { $0.resume() }
    }

    var isHolding: Bool { hand.withLock { !$0.waiting.isEmpty } }

    func open(signedAnswers: Bool? = nil) {
        state.yield(.open(Hello(mac: "studio-mac", signedAnswers: signedAnswers)))
    }
    func lose(_ why: Why) { state.yield(.closed(why)) }
    func happen(_ event: EventRecord) { note.yield(.event(event)) }
}

/// A session on a `FakeLink`, at the mockups' time until a test moves it.
@MainActor
final class World {
    let link: FakeLink
    let session: Session
    private let time = Time()
    private var seq = 900

    private final class Time: Sendable {
        let now = Mutex(Date(timeIntervalSince1970: 1_798_109_040))
    }

    /// The phone is new for as long as `newFor` says, if it does.
    init(
        grace: Duration = .zero, newFor: Duration? = nil, writesOnce: Bool = true,
        answerMeans: AnswerMeans = .none, patience: Duration = .seconds(3), in folder: URL? = nil
    ) {
        link = FakeLink(writesOnce: writesOnce, answerMeans: answerMeans)
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = .gmt
        let clock = WallClock(calendar: calendar) { [time] in time.now.withLock { $0 } }
        session = Session(
            link: link, clock: clock, grace: grace, newFor: newFor, patience: patience, in: folder)
    }

    static func open(
        writesOnce: Bool = true, answerMeans: AnswerMeans = .none, patience: Duration = .seconds(3),
        in folder: URL? = nil
    ) async throws -> World {
        let world = World(
            writesOnce: writesOnce, answerMeans: answerMeans, patience: patience, in: folder)
        world.session.start()
        try await world.connect()
        _ = world.link.asked()
        return world
    }

    func connect() async throws {
        link.open()
        try await until { self.session.isOpen }
        await session.settled()
    }

    func pass(_ seconds: TimeInterval) {
        time.now.withLock { $0 += seconds }
    }

    var acme: FactoryStore {
        get throws { try #require(session.stores["acme"]) }
    }

    /// Something happens in a factory; back once all it led to is done.
    @discardableResult
    func happen(
        _ kind: String, _ subject: String, in factory: String = "acme",
        _ data: EventRecord.More? = nil
    ) async throws -> [String] {
        _ = link.asked()
        seq += 1
        let event = EventRecord(
            seq: seq, factory: factory, kind: kind, subject: subject, data: data)
        link.happen(event)
        let store = try #require(session.stores[factory])
        try await until { store.lastSeq == event.seq }
        await session.settled()
        return link.asked().sorted()
    }

    func until(_ isSo: () -> Bool) async throws {
        for _ in 0..<2_000 where !isSo() {
            try await Task.sleep(for: .milliseconds(1))
        }
        try #require(isSo(), "it never came")
    }
}
