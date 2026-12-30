import ForgeDemo
import ForgeLink
import ForgeWire
import Foundation

/// The made-up factory, whose chat goes back 600 messages. Each older page
/// takes a moment, as from a Mac.
final class OlderLink: ForgeLink.Link {
    private let demo = DemoLink()
    private let total = 600
    /// How many lines the messages have under their first, where they're mixed.
    private static let more = [0, 0, 3, 0, 1, 6, 0]
    private let isMixed: Bool
    private let wait: Duration

    init(isMixed: Bool, wait: Duration) {
        (self.isMixed, self.wait) = (isMixed, wait)
    }

    var states: AsyncStream<LinkState> { demo.states }
    /// No bot is at a reply.
    let notes = AsyncStream<Note> { _ in }
    func connect() { demo.connect() }
    func close() { demo.close() }

    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        guard method == .channelHistory else { return try await demo.call(method, params) }
        let asked = try Wire.decode(HistoryParams.self, from: params)
        guard asked.channel == "all" else { return try await demo.call(method, params) }
        if asked.before != nil { try await Task.sleep(for: wait) }
        let last = (asked.before ?? total + 1) - 1
        guard last > 0 else { return Data("[]".utf8) }
        let messages = (max(1, last - asked.limit + 1)...last).map { seq in
            let more = isMixed ? String(repeating: "\\n\\nWords under it.", count: Self.more[seq % 7]) : ""
            return """
                {"seq": \(seq), "id": "m\(seq)", "channel": "all", "ts_ms": 1798109000000,
                 "author": "lead", "author_kind": "bot", "text": "Message \(seq).\(more)"}
                """
        }
        return Data("[\(messages.joined(separator: ","))]".utf8)
    }
}
