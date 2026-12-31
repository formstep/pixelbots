import ForgeWire

/// A walk through your messages in one chat. Held only while you recall;
/// editing ends it. No sending or storage belongs here.
public struct Recall {
    private var words: [String] = []
    private var at: Int?

    public init() {}

    public mutating func edited(_ draft: String) {
        if let at, words[at] != draft { self = Recall() }
    }

    /// None means the editor should keep the arrow for itself.
    public mutating func move(older: Bool, draft: String, messages: [MessageInfo]) -> String? {
        edited(draft)
        if at == nil {
            guard older, draft.isEmpty else { return nil }
            words = messages.reversed().filter { $0.authorKind == .known(.you) }.map(\.text)
            guard !words.isEmpty else { return nil }
            at = 0
            return words[0]
        }
        guard let at else { return nil }
        let next = older ? min(at + 1, words.count - 1) : at - 1
        guard next >= 0 else {
            self = Recall()
            return ""
        }
        self.at = next
        return words[next]
    }
}
