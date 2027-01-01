import ForgeWire

/// Accepted work takes its answer's place in the lead chat. All identities
/// are local to the feed; no synthetic message is ever sent or persisted.
public struct ChatResults: Sendable {
    public struct Group: Equatable, Sendable {
        public let results: [ResultInfo]
        public let more: Int
        public let project: String
        public let atMs: Int
    }

    public private(set) var groups: [String: Group] = [:]
    public private(set) var inserted: [MessageInfo] = []
    public private(set) var removed: Set<String> = []
    public let cards: Set<Int>

    public init(results: [ResultInfo], done: Set<Int>, messages: [MessageInfo], notBefore: Int = .min) {
        let accepted = results.filter { done.contains($0.card) && ($0.doneAtMs ?? $0.atMs) >= notBefore }
            .sorted { ($0.doneAtMs ?? $0.atMs, $0.card) < ($1.doneAtMs ?? $1.atMs, $1.card) }
        cards = Set(accepted.map(\.card))
        guard !accepted.isEmpty else { return }
        let answers = messages.filter { $0.authorKind == .known(.forge) && $0.approval?.answers != nil }
        struct Event {
            let at: Int
            let id: String
            var result: ResultInfo?
            var receipt: Bool = false
        }
        var events: [Event] = []
        var replaced: Set<String> = []
        for result in accepted {
            let at = result.doneAtMs ?? result.atMs
            let receipt = answers.filter {
                Self.isAcceptance($0.text, of: result.card) && !replaced.contains($0.id)
            }.min { abs($0.tsMs - at) < abs($1.tsMs - at) }
            if let receipt { replaced.insert(receipt.id) }
            events.append(Event(at: at, id: receipt?.id ?? "result \(result.card)", result: result, receipt: receipt != nil))
        }
        events += messages.filter { !replaced.contains($0.id) }.map { Event(at: $0.tsMs, id: $0.id) }
        events.sort { ($0.at, $0.id) < ($1.at, $1.id) }
        var start = 0
        while start < events.count {
            let first = events[start]
            guard let result = first.result else { start += 1; continue }
            var end = start + 1
            while end < events.count, events[end].result?.project == result.project { end += 1 }
            let together = events[start..<end]
            groups[first.id] = Group(results: Array(together.compactMap(\.result).prefix(3)),
                                     more: max(0, together.count - 3), project: result.project, atMs: first.at)
            removed.formUnion(together.dropFirst().filter(\.receipt).map(\.id))
            if !first.receipt {
                inserted.append(MessageInfo(id: first.id, author: "forge", authorKind: .known(.forge), text: "", tsMs: first.at))
            }
            start = end
        }
    }

    /// A complete acceptance line, not a number mentioned in a question's
    /// answer. Today's forged emits no durable Done answer notice; in that
    /// case only the known session receipt yields and a display row is added.
    private static func isAcceptance(_ words: String, of card: Int) -> Bool {
        let line = "You said #\(card) is done"
        return words == line || words == line + "."
    }
}
