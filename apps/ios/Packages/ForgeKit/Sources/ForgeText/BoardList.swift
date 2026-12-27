import ForgeWire

/// A project's cards as one list: each column with its own, and none that's
/// empty. What goes on is before the backlog, and what's done is last
/// (docs/spec-ios.md §5.7).
public struct BoardList: Hashable, Sendable {
    public struct Column: Hashable, Sendable, Identifiable {
        public var id: String
        public var name: String
        /// All its cards, in the board's order; of one that acts as done,
        /// the newest first.
        public var cards: [CardInfo]
        /// Those that show before "Show all 37" is tapped. One that asks you,
        /// or is finished and waits for your word, is always among them.
        public var folded: [CardInfo]
    }

    public var columns: [Column]

    /// How many of a column show where what's in it isn't going on: of the
    /// backlog the first, of what's done the newest.
    static let most = 5

    public init(_ board: BoardInfo) {
        let named = board.columns.map(\.column)
        // A column the board didn't list still shows its cards.
        var infos = named
        for card in board.cards where !infos.contains(where: { $0.id == card.shownIn.id }) {
            infos.append(card.shownIn)
        }
        columns = Self.turned(infos).compactMap { info in
            var cards = board.cards.filter { $0.shownIn.id == info.id }
            guard !cards.isEmpty else { return nil }
            if info.actsAs == .known(.done) {
                cards.sort { ($0.updatedAtMs, $0.number) > ($1.updatedAtMs, $1.number) }
            }
            let folds = [.known(.backlog), .known(.done)].contains(info.actsAs)
            let first = folds ? cards.prefix(Self.most) : cards[...]
            let behind = cards.dropFirst(first.count)
            return Column(
                id: info.id, name: inALine(info.name), cards: cards,
                folded: first + behind.filter { [.asksYou, .finished].contains($0.standing) })
        }
    }

    private static func turned(_ columns: [ColumnInfo]) -> [ColumnInfo] {
        let its = { (kind: CardColumn) in columns.filter { $0.actsAs == .known(kind) } }
        let (backlog, done) = (its(.backlog), its(.done))
        return columns.filter { !backlog.contains($0) && !done.contains($0) } + backlog + done
    }
}

extension CardInfo {
    /// How the run it started stands, as the Mac's board has it
    /// (crates/forge/src/cards.rs). None in Done once that has ended by
    /// itself: the column says it. Before it's started again, what it waits
    /// for says more than how the last one ended.
    public var standing: Standing? {
        guard let run else { return nil }
        let isHeld = [.known(.backlog), .known(.ready)].contains(column) && waitsFor?.isEmpty == false
        if isHeld, run.status.isEnd { return nil }
        guard run.status == .known(.completed) else {
            return Standing.of(run: run.status, waits: run.waitReason)
        }
        return column == .known(.done) ? nil : .finished
    }

    /// What follows its state: `waits for #61`, `urgent`.
    public var notes: [String] {
        var notes: [String] = []
        if let waitsFor, !waitsFor.isEmpty {
            notes.append("waits for " + waitsFor.map { "#\($0)" }.joined(separator: ", "))
        }
        switch priority {
        case .known(.urgent), .known(.high), .other: notes.append(inALine(priority.text))
        case .known(.normal), .known(.low): break
        }
        return notes
    }
}
