import ForgeWire

/// A run that waits for you without an ask: Forge stopped under it, your
/// Claude limit did, or its Claude Code says nothing.
public struct LeftRun: Hashable, Sendable {
    public let run: RunSummary
    /// After its bot's name: `developer was interrupted`.
    public let head: String
    /// The card or the words it's about.
    public let title: String
    public let words: String

    /// None for a run that goes on, has ended or asks.
    public init?(_ run: RunSummary, _ leader: Leader) {
        let (what, words): (String, String)
        switch run.standing {
        case .known(.interrupted):
            (what, words) = (
                "was interrupted",
                "Pixelbots stopped while it worked. It can go on from the last thing it finished, or you give it up."
            )
        case .known(.canGoOn):
            (what, words) = (
                "can go on", "Your plan's limit stopped it. The limit has reset, so it can go on from where it was."
            )
        case .known(.notStarting):
            (what, words) = (
                "hasn't started",
                """
                Claude Code was started for it and says nothing. macOS may be asking you about it, in a \
                window of its own, as it can after an update. The run goes on by itself once it starts.
                """
            )
        default: return nil
        }
        self.run = run
        self.words = words
        head = "\(inALine(run.bot)) \(what)"
        title =
            switch Work(run, leader) {
            case .card(let number, let title): title ?? "Card #\(number)"
            case .words(let words): words
            }
    }

    /// Of `runs`, the one that has waited longest first.
    public static func all(in runs: [RunSummary], _ leader: Leader) -> [Self] {
        runs.compactMap { Self($0, leader) }
            .sorted { ($0.run.updatedAtMs, $0.run.number) < ($1.run.updatedAtMs, $1.run.number) }
    }
}
