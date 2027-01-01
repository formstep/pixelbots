// What forged says of a factory: its bots, projects, runs, routines
// and tokens. Only the fields the app shows are here (docs/spec-ios.md §8.9).

public struct FactorySummary: Decodable, Hashable, Sendable {
    public var id: String
    public var name: String
    public var state: Word<FactoryState>
    public var problem: String?
    /// The bots you deleted. Left out where there's none.
    public var deletedBots: [DeletedBot]?
}

/// A bot that's gone, and still named on what it said and did.
public struct DeletedBot: Decodable, Hashable, Sendable {
    public var id: String
    public var face: Face
}

/// Which face a bot has, by number. The Mac picks it.
public struct Face: Decodable, Hashable, Sendable {
    public var shape: UInt
    public var hue: UInt
}

public struct BotInfo: Decodable, Hashable, Sendable {
    public var id: String
    public var name: String
    public var description: String
    public var face: Face
    /// None when it's idle.
    public var standing: Word<Stands>?
    /// The number of its newest open run.
    public var run: Int?
    /// Whether it may propose a project. Left out where it may not.
    public var proposesProjects: Bool?
    /// The same for a bot.
    public var proposesBots: Bool?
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
    /// When it starts what it starts, in words: `every day at 17:45`.
    public var when: String?
    /// The project it watches or works in, if its file names one.
    public var project: String?
    /// What its bot is told to do; empty for a workflow.
    public var instruction: String?
    /// What holds it back, in words: `3 runs a day`.
    public var guards: [String]?
}

/// Something that happened to a routine, of `routine.history`.
public struct RoutineFire: Decodable, Hashable, Sendable {
    public enum Outcome: String, Sendable, CaseIterable {
        case started, refused
        case overBudget = "over_budget"
        case tooDeep = "too_deep"
        case factoryOverBudget = "factory_over_budget"
        case noProject = "no_project"
    }

    /// `run #151 failed`
    public var event: String
    public var outcome: Word<Outcome>
    public var firedAtMs: Int
    /// What it started, if it did.
    public var run: Started?
    public var workflowRun: Started?

    public struct Started: Decodable, Hashable, Sendable {
        public var number: Int
        public var status: Word<RunStatus>
    }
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
        public var tokens: Int
    }

    /// The tokens a day that routines start nothing over.
    public var dailyTokens: Int
    public var today: Used
    /// This week by day, from Monday to today.
    public var week: [Day]
    /// How many of today's runs failed.
    public var failed: Int
    /// How many times bots asked for you today.
    public var asks: Int
    /// How long you took to answer those you did, on average.
    public var answeredInMs: Int?
}
