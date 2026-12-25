// What forged says of a factory: its bots, projects, runs, routines
// and tokens. Only the fields the app shows are here (docs/spec-ios.md §8.9).

public struct FactorySummary: Decodable, Hashable, Sendable {
    public var id: String
    public var name: String
    public var state: Word<FactoryState>
    public var problem: String?
}

public struct BotInfo: Decodable, Hashable, Sendable {
    public var id: String
    public var name: String
    public var description: String
    public var status: Word<BotStatus>
    /// The number of its newest open run.
    public var run: Int?
}

public struct ProjectInfo: Decodable, Hashable, Sendable {
    public var name: String
    /// Its instructions, which every bot follows there.
    public var about: String
    /// The bots that read its chat, beside the lead.
    public var bots: [String]
    /// The bot that answers what names none, the same in every project: the
    /// lead, if the factory has one.
    public var answers: String?
    /// How many of its cards are in Ready or later and not done.
    public var open: Int
    /// Whether something in its chat or on one of its cards waits for you.
    public var waits: Bool
    /// When it was last used.
    public var lastAtMs: Int
    /// Whether nothing goes on there.
    public var quiet: Bool
    /// The name of the folder its bots work in; without one they work
    /// without files.
    public var folder: String?
    /// The one that work which names none is for. One is, always.
    public var main: Bool
}

public struct RunSummary: Decodable, Hashable, Sendable {
    public var number: Int
    public var bot: String
    /// The place it's in: `all`, a project's name, a bot's chat as `@qa`, or
    /// a card as `#62`.
    public var channel: String
    public var status: Word<RunStatus>
    public var waitReason: Word<WaitReason>?
    public var createdAtMs: Int
    public var updatedAtMs: Int
    public var error: String?
    public var card: Int?
    public var routine: String?
    /// How the message that asked for it begins.
    public var asked: String?
    /// How the last thing its bot wrote begins.
    public var said: String?
}

public struct RoutineList: Decodable, Hashable, Sendable {
    /// Whether the Mac that answers is the one that runs them.
    public var here: Bool
    public var pausedAtMs: Int?
    public var routines: [RoutineInfo]
}

public struct RoutineInfo: Decodable, Hashable, Sendable {
    public var name: String
    public var action: RoutineAction
    public var `switch`: Word<RoutineSwitch>
    public var nextMs: Int?
}

public enum RoutineAction: Hashable, Sendable {
    case bot(String)
    case workflow(String)
    /// A kind this app doesn't know, by its word.
    case other(String)
}

extension RoutineAction: Decodable {
    private enum Keys: String, CodingKey {
        case kind, bot, workflow
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: Keys.self)
        switch try container.decode(String.self, forKey: .kind) {
        case "bot": self = .bot(try container.decode(String.self, forKey: .bot))
        case "workflow": self = .workflow(try container.decode(String.self, forKey: .workflow))
        case let kind: self = .other(kind)
        }
    }
}

public struct UsageSummary: Decodable, Hashable, Sendable {
    public struct Used: Decodable, Hashable, Sendable {
        public var tokens: Int
    }

    public struct Day: Decodable, Hashable, Sendable {
        public var fromMs: Int
    }

    /// The tokens a day that routines start nothing over.
    public var dailyTokens: Int
    public var today: Used
    /// This week by day, from Monday to today.
    public var week: [Day]
}
