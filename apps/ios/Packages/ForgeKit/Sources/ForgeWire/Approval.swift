/// Something that waits for the person.
public struct ApprovalInfo: Hashable, Sendable {
    public var id: Int
    public var run: Int?
    /// A bot's id, or `forge`.
    public var requestedBy: String
    /// The place it arose in, as a run's. None for what's nobody's place,
    /// such as a changed file.
    public var channel: String?
    public var ask: Ask
    /// Whether the ask holds something this app doesn't know: a field, a kind
    /// or a word a newer Forge sends. It's answered on the Mac then
    /// (docs/spec-ios.md §6.7).
    public var holdsMore = false
    /// What a phone signs its answer for: forged's hash of the ask as it sent
    /// it. None for one that takes no signed answer from a phone, or that
    /// isn't sent whole (docs/spec-relay.md §6.2).
    public var shown: String?
    public var createdAtMs: Int
}

extension ApprovalInfo: Decodable {
    private enum Keys: String, CodingKey {
        case id, run, requestedBy, channel, ask, shown, createdAtMs
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: Keys.self)
        id = try container.decode(Int.self, forKey: .id)
        run = try container.decodeIfPresent(Int.self, forKey: .run)
        requestedBy = try container.decode(String.self, forKey: .requestedBy)
        channel = try container.decodeIfPresent(String.self, forKey: .channel)
        ask = try container.decode(Ask.self, forKey: .ask)
        // Never throws: one that can't be checked would take the others in the
        // list with it.
        holdsMore = (try? container.superDecoder(forKey: .ask)).map(Known.ask.isAll) != true
        shown = try container.decodeIfPresent(String.self, forKey: .shown)
        createdAtMs = try container.decode(Int.self, forKey: .createdAtMs)
    }
}

/// What's asked, as crates/forge-proto/src/approvals.rs has it.
public enum Ask: Hashable, Sendable {
    case permission(Permission)
    case budget(Budget)
    case gate(Gate)
    case runStart(RunStart)
    case question(Question)
    case mention(Mention)
    /// Whether a card whose work ended by itself is done.
    case done(Done)
    /// A file that decides what bots may do changed outside Forge.
    case trust(Trust)
    /// Rules for the team.
    case proposal(Proposal)
    /// A text a bot proposes for a file of the factory.
    case text(Text)
    case mcpTools(McpTools)
    /// A project to make, with its first cards.
    case plan(Plan)
    case projectChange(ProjectChange)
    /// A bot to make.
    case newBot(NewBotAsk)
    /// What a bot is told from now on.
    case botChange(BotChange)
    case readCode(ReadCode)
    /// Any other kind, by its word, and one this app can't read.
    case other(String)

    /// A run that reached a budget, which asks to go on.
    public struct Budget: Decodable, Hashable, Sendable {
        /// `its tool-call budget (150 calls)`.
        public var reached: String
        /// `150 more tool calls`.
        public var more: String
    }

    public struct Gate: Decodable, Hashable, Sendable {
        public var workflow: String
        public var run: Int
        public var step: String
        public var card: Int?
        public var commit: String?
    }

    /// A bot that asks another for work.
    public struct RunStart: Decodable, Hashable, Sendable {
        /// The one it would start.
        public var bot: String
        public var by: String
        public var channel: String
        public var text: String
        public var model: String?
        /// None if Forge can't read which it's for.
        public var project: String?
        public var folder: Folder?
        public var tainted: Bool?

        public struct Folder: Decodable, Hashable, Sendable {
            public var name: String
            /// Whether it's on the Mac.
            public var linked: Bool
        }
    }

    public struct Question: Decodable, Hashable, Sendable {
        /// The bot's few words for what it asks: `which button to use`.
        public var about: String
        public var question: String
        public var choices: [String]
        public var tainted: Bool?
    }

    public struct Mention: Decodable, Hashable, Sendable {
        public var bot: String
        public var channel: String
        public var text: String
        public var tainted: Bool?
    }

    public struct Trust: Decodable, Hashable, Sendable {
        public var path: String
        public var change: Word<FileNews>
        public var diff: [DiffLine]?
        /// How many changed lines aren't in it.
        public var more: Int?
        /// Whether it changed again since, so that a yes is refused.
        public var stale: Bool?
    }

    public struct Proposal: Decodable, Hashable, Sendable {
        public var bot: String
        public var file: String
        public var rules: [String]
    }

    public struct Text: Hashable, Sendable {
        public enum Kind: String, Sendable, CaseIterable {
            case skillChange = "skill_change"
            case brief, term, decision
        }

        public var kind: Kind
        public var bot: String
        /// The skill's, the brief's or the decision's name, or the term.
        public var name: String
        /// The words a term avoids. None for the others.
        public var avoid: [String]
        public var file: String
        public var reason: String
        public var tainted: Bool
        public var diff: [DiffLine]
        public var more: Int
        /// Whether a yes is refused, as the file is another now.
        public var stale: Bool
    }

    public struct McpTools: Decodable, Hashable, Sendable {
        public var server: String
        /// Its command line or address.
        public var reach: String
        public var settings: [String]
        /// Whether you OK'd the server as it is.
        public var known: Bool
        public var tools: [Tool]

        /// Whether it asks about the server alone, before it's started.
        public var isServerOnly: Bool { !known && tools.isEmpty }

        public struct Tool: Decodable, Hashable, Sendable {
            public var name: String
            public var description: String
            /// Their names.
            public var arguments: [String]
            /// The complete input schema, in the server's words. Missing on
            /// older Macs: a list of names never substitutes for it.
            public var schema: String?
            /// Whether you OK'd another version of it.
            public var changed: Bool
        }
    }
}

/// A line of a change to a file, or how many are left out.
public struct DiffLine: Decodable, Hashable, Sendable {
    public enum Kind: String, Sendable, CaseIterable {
        case kept, added, removed, gap
    }

    public var kind: Word<Kind>
    /// Its number, or how many of a gap.
    public var line: Int
    public var text: String
}

public enum FileNews: String, Sendable, CaseIterable {
    case new, changed, deleted
}

extension Ask: Decodable {
    private enum Keys: String, CodingKey {
        case kind
    }

    /// One it can't read is one it doesn't know: the others still show.
    public init(from decoder: any Decoder) throws {
        let kind = try decoder.container(keyedBy: Keys.self).decode(String.self, forKey: .kind)
        self = (try? Self.read(kind, decoder)) ?? .other(kind)
    }

    private static func read(_ kind: String, _ decoder: any Decoder) throws -> Ask {
        switch kind {
        case "permission": .permission(try Permission(from: decoder))
        case "budget": .budget(try Budget(from: decoder))
        case "gate": .gate(try Gate(from: decoder))
        case "run_start": .runStart(try RunStart(from: decoder))
        case "question": .question(try Question(from: decoder))
        case "mention": .mention(try Mention(from: decoder))
        case "done": .done(try Done(from: decoder))
        case "trust": .trust(try Trust(from: decoder))
        case "proposal": .proposal(try Proposal(from: decoder))
        case "mcp_tools": .mcpTools(try McpTools(from: decoder))
        case "plan": .plan(try Plan(from: decoder))
        case "project_change": .projectChange(try ProjectChange(from: decoder))
        case "new_bot": .newBot(try NewBotAsk(from: decoder))
        case "bot_change": .botChange(try BotChange(from: decoder))
        case "read_code": .readCode(try ReadCode(from: decoder))
        default:
            if let text = Text.Kind(rawValue: kind) {
                .text(try Text(text, from: decoder))
            } else {
                .other(kind)
            }
        }
    }
}

extension Ask.Text {
    private enum Keys: String, CodingKey {
        case bot, name, skill, term, avoid, file, reason, tainted, diff, more, stale
    }

    fileprivate init(_ kind: Kind, from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: Keys.self)
        let named: Keys =
            switch kind {
            case .skillChange: .skill
            case .term: .term
            case .brief, .decision: .name
            }
        self.kind = kind
        bot = try container.decode(String.self, forKey: .bot)
        name = try container.decode(String.self, forKey: named)
        avoid = try container.decodeIfPresent([String].self, forKey: .avoid) ?? []
        file = try container.decode(String.self, forKey: .file)
        reason = try container.decode(String.self, forKey: .reason)
        tainted = try container.decode(Bool.self, forKey: .tainted)
        diff = try container.decodeIfPresent([DiffLine].self, forKey: .diff) ?? []
        more = try container.decodeIfPresent(Int.self, forKey: .more) ?? 0
        stale = try container.decodeIfPresent(Bool.self, forKey: .stale) ?? false
    }
}

extension Ask {
    /// How many changed lines forged left out of it.
    public var leftOut: Int {
        switch self {
        case .permission(let permission):
            switch permission.target {
            case .file(let file): file.write?.more ?? 0
            case .edit(let edit): edit.description?.more ?? 0
            default: 0
            }
        case .trust(let trust): trust.more ?? 0
        case .text(let text): text.more
        default: 0
        }
    }
}
