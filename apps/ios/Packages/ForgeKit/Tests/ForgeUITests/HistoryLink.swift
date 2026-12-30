import ForgeWire
import Foundation
import Synchronization

@testable import ForgeLink

/// Contiguous history with deliberate bot-only pages, refusals and late
/// answers. Everything else remains the local made-up factory.
final class HistoryLink: Link {
    private let demo = StagedLink(isWriting: false)
    var states: AsyncStream<LinkState> { demo.states }
    var notes: AsyncStream<Note> { demo.notes }
    let canSend = true
    let total: Int
    let yours: Set<Int>
    let largest: Int
    let channel: String
    /// The run that wrote every bot's message, where one did.
    let run: String?
    /// The messages that are longer than a chat shows.
    let long: Set<Int>
    /// Whether they're of many heights, from a line to most of a screen.
    let isMixed: Bool
    /// The message that has so many characters without a line break.
    let unbroken: (seq: Int, count: Int)?

    private struct Hand {
        var older: [HistoryParams] = []
        var failure: (before: Int, words: String)?
        var holds = false
        var waiting: [CheckedContinuation<Void, Never>] = []
    }
    private let hand = Mutex(Hand())

    init(
        total: Int, yours: Set<Int>, largest: Int = 50, channel: String = "all", run: String? = nil,
        long: Set<Int> = [], isMixed: Bool = false,
        unbroken: (seq: Int, count: Int)? = nil
    ) {
        (self.total, self.yours, self.largest, self.channel) = (total, yours, largest, channel)
        (self.run, self.long, self.isMixed, self.unbroken) = (run, long, isMixed, unbroken)
    }

    func connect() { demo.connect() }
    func close() { demo.close() }
    var older: [HistoryParams] { hand.withLock(\.older) }
    var isHolding: Bool { hand.withLock { !$0.waiting.isEmpty } }
    func hold() { hand.withLock { $0.holds = true } }
    func release() {
        let waiting = hand.withLock { hand in
            defer { hand.holds = false; hand.waiting = [] }
            return hand.waiting
        }
        waiting.forEach { $0.resume() }
    }
    func fail(before: Int?, words: String?) {
        hand.withLock { $0.failure = before.flatMap { before in words.map { (before, $0) } } }
    }

    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        guard method == .channelHistory else { return try await demo.call(method, params) }
        let history = try Wire.decode(HistoryParams.self, from: params)
        guard history.channel == channel else { return try await demo.call(method, params) }
        if let before = history.before {
            hand.withLock { $0.older.append(history) }
            await withCheckedContinuation { continuation in
                let held = hand.withLock { hand in
                    guard hand.holds else { return false }
                    hand.waiting.append(continuation)
                    return true
                }
                if !held { continuation.resume() }
            }
            if let failure = hand.withLock(\.failure), failure.before == before {
                throw LinkError.refused(RpcError(code: 3, message: failure.words))
            }
            if history.limit > largest {
                throw LinkError.refused(RpcError(
                    code: 3, message: "the answer is too long for a phone; ask for less"))
            }
        }
        return data(before: history.before, limit: history.limit)
    }

    func newest(_ count: Int) throws -> [MessageInfo] {
        try Wire.decode([MessageInfo].self, from: data(before: nil, limit: count))
    }

    private func data(before: Int?, limit: Int) -> Data {
        let last = min(total, (before ?? (total + 1)) - 1)
        let first = max(1, last - limit + 1)
        guard first <= last else { return Data("[]".utf8) }
        let messages = (first...last).map { seq in
            let own = yours.contains(seq)
            let its = own ? nil : run.map { "\"\($0)\"" }
            let more = if let unbroken, unbroken.seq == seq {
                String(repeating: " and more words", count: unbroken.count / 15)
            } else if long.contains(seq) {
                String(repeating: "\\n\\nMore of a long message.", count: 600)
            } else if isMixed {
                (0..<seq * 7 % 13).map { "\\n\\nWords \($0) of \(seq)." }.joined()
            } else {
                ""
            }
            return """
                {"seq": \(seq), "id": "m\(seq)", "channel": "\(channel)", "ts_ms": 1798109000000,
                 "author": "\(own ? "you" : "lead")", "author_kind": "\(own ? "you" : "bot")",
                 "run_id": \(its ?? "null"), "text": "Message \(seq).\(more)"}
                """
        }
        return Data("[\(messages.joined(separator: ","))]".utf8)
    }
}
