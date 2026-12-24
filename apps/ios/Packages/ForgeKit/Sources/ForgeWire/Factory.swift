// What forged says of a factory: its bots, channels, runs, routines and
// tokens. Only the fields the app shows are here (docs/spec-ios.md §8.9).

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

public struct ChannelInfo: Decodable, Hashable, Sendable {
    public var name: String
    /// Empty when every bot is in it.
    public var members: [String]
}

public struct RunSummary: Decodable, Hashable, Sendable {
    public var number: Int
    public var bot: String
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
