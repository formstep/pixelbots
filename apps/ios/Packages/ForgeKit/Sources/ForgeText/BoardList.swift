import ForgeWire

/// A board as one list: each column with its cards (docs/spec-ios.md §5.7).
public struct BoardList: Hashable, Sendable {
    public struct Column: Hashable, Sendable, Identifiable {
        public var id: String
        public var name: String
        /// All its cards, in the board's order; of one that acts as done,
        /// the newest first.
        public var cards: [CardInfo]
        /// How many show before "Show all 37" is tapped.
        public var folded: Int
    }

    public var columns: [Column]

    static let newestDone = 5

    public init(_ board: BoardInfo) {
        let named = board.columns.map(\.column)
        // A column the board didn't list still shows its cards.
        var infos = named
        for card in board.cards where !infos.contains(where: { $0.id == card.shownIn.id }) {
            infos.append(card.shownIn)
        }
        columns = infos.map { info in
            let cards = board.cards.filter { $0.shownIn.id == info.id }
            let isDone = info.actsAs == .known(.done)
            return Column(
                id: info.id, name: inALine(info.name),
                cards: isDone
                    ? cards.sorted { ($0.updatedAtMs, $0.number) > ($1.updatedAtMs, $1.number) }
                    : cards,
                folded: isDone ? min(cards.count, Self.newestDone) : cards.count)
        }
    }
}

/// A board's name: its project's, or "Board" for the factory's own.
public func boardName(_ project: String?) -> String {
    project.map(inALine) ?? "Board"
}

extension CardInfo {
    /// How the run it started stands. None once that's done: the column says
    /// where the work is.
    public var standing: Standing? {
        guard let run, run.status != .known(.completed) else { return nil }
        return Standing.of(run: run.status, waits: run.waitReason)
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

extension ChannelInfo {
    /// Who's in it: `lead, developer`, or `every bot`.
    public func who(among bots: [BotInfo]) -> String {
        let everyone =
            members.isEmpty || !bots.isEmpty && bots.allSatisfy { members.contains($0.id) }
        return everyone ? "every bot" : members.map(inALine).joined(separator: ", ")
    }
}
