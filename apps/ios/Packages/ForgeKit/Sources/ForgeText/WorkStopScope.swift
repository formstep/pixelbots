import ForgeWire

/// What the work-page Stop names. Keep run identity as well as the name:
/// a replacement run of the same bot needs a fresh confirmation too.
public struct WorkStopScope: Hashable, Sendable {
    public struct Run: Hashable, Sendable {
        public let number: Int
        public let id: String
        public let bot: String
    }

    public let card: Int
    public let title: String
    public let runs: [Run]

    public init(card: Int, title: String, runs: [RunSummary]) {
        self.card = card
        self.title = title
        self.runs = runs.filter { $0.isActive && $0.card == card }
            .sorted { $0.number < $1.number }
            .map { Run(number: $0.number, id: $0.id, bot: $0.bot) }
    }

    public var words: String {
        "Stops work on \(inALine(title)) by:\n"
            + runs.map { inALine($0.bot) }.joined(separator: "\n")
            + "\n\nBots they asked for help stop too."
    }
}
