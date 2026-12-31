// A project a bot proposes, and a change to one, as
// crates/forge-proto/src/approvals/plan.rs has them.

extension Ask {
    /// A project a bot proposes: a yes makes all of it, a no nothing.
    public struct Plan: Decodable, Hashable, Sendable {
        /// The bot that proposes it.
        public var by: String
        public var project: String
        /// What every bot in it is told.
        public var instructions: String
        public var bots: [String]
        /// Those of them a yes makes. Never left out, so that a plan that
        /// makes some doesn't pass for one that makes none.
        public var newBots: [NewBot]
        /// The folder it works in, by name; without one it works without files.
        public var folder: String?
        /// Where that is on the Mac.
        public var path: String?
        /// Card 1 is the first.
        public var cards: [Card]
        /// The routines a yes sets off. Never left out, so that a plan that
        /// sets some off doesn't pass for one that sets off none.
        public var setsOff: [SetsOff]
        /// Whether the run that proposed it had read content from outside:
        /// none of its cards starts then.
        public var tainted: Bool
        /// Why it can't be made as it's shown: a yes is refused then.
        public var stale: String?

        public struct Card: Decodable, Hashable, Sendable {
            public var title: String
            public var text: String
            public var bot: String
            /// The plan's cards that come first, by their numbers in it.
            public var after: [Int]
            public var then: Word<Then>
            /// `a run of developer`; empty for one in Backlog.
            public var work: String
        }

        /// What a yes does with a card.
        public enum Then: String, Sendable, CaseIterable {
            case starts
            /// It starts by itself once the cards before it are done.
            case waits
            case backlog
        }

        public struct SetsOff: Decodable, Hashable, Sendable {
            public var routine: String
            /// `triage`, or ``the workflow `heal` ``.
            public var starts: String
            public var cards: [Int]
        }
    }

    /// A change a bot proposes to a project: only what would change.
    public struct ProjectChange: Decodable, Hashable, Sendable {
        public var by: String
        public var project: String
        /// Whole, line by line.
        public var instructions: [DiffLine]?
        public var bots: Was<[String]>?
        public var tainted: Bool
        /// As a plan's.
        public var stale: String?
    }

    /// A bot that isn't there yet: all that a yes makes of it.
    public struct NewBot: Decodable, Hashable, Sendable {
        public var id: String
        public var name: String
        /// The proposing bot's words, as are its name and instructions.
        public var job: String
        /// What it may do without asking, asks before and never does, in
        /// Forge's words.
        public var may: String
        public var asks: String
        public var never: String?
        /// Whole.
        public var instructions: String
    }

    public struct NewBotAsk: Decodable, Hashable, Sendable {
        public var by: String
        public var bot: NewBot
        /// As a plan's.
        public var stale: String?
    }

    /// New instructions for a bot there is. Nothing else of it changes.
    public struct BotChange: Decodable, Hashable, Sendable {
        public var by: String
        public var bot: String
        /// What a yes writes, from the factory's folder.
        public var file: String
        /// Whole, line by line.
        public var instructions: [DiffLine]
        /// Whether you're asked anew: they changed after you were asked.
        public var again: Bool
        /// Whether they changed since: a yes changes nothing then.
        public var changed: Bool
        /// As a plan's.
        public var stale: String?
    }

    /// Whether a new factory's lead may read your code, which Forge asks once.
    public struct ReadCode: Decodable, Hashable, Sendable {
        /// The lead.
        public var bot: String
        /// Where your code is, as you'd write it: `~/git/shop`.
        public var folder: String
    }

    /// What an answer that's kept would keep.
    public enum Keep: Hashable, Sendable {
        /// These rules: `npx playwright test …`, or `files.delete`.
        case rules([String])
        /// None can be: only once or no, and why.
        case onlyOnce(String)
    }
}

extension Ask.Keep: Decodable {
    private enum Keys: CodingKey {
        case rules, onlyOnce
    }

    public init(from decoder: any Decoder) throws {
        let fields = try decoder.container(keyedBy: Keys.self)
        if let rules = try fields.decodeIfPresent([String].self, forKey: .rules) {
            self = .rules(rules)
        } else {
            self = .onlyOnce(try fields.decode(String.self, forKey: .onlyOnce))
        }
    }
}
