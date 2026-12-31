extension Ask {
    /// Something a bot may not do yet.
    public struct Permission: Decodable, Hashable, Sendable {
        public var target: Target
        /// The bot's words for why.
        public var reason: String?
        /// Only the Mac app keeps any.
        public var keep: Keep?
    }

    public enum Target: Hashable, Sendable {
        case command(Command)
        case file(File)
        /// A card to make.
        case card(NewCard)
        case comment(Comment)
        case move(Move)
        case edit(Edit)
        case tool(Tool)
        case other(String)
    }

    public struct Command: Decodable, Hashable, Sendable {
        public var line: String
        /// The commands in it that aren't allowed yet.
        public var asking: [String]
        public var cwd: String
        /// Those that would be given secrets.
        public var given: [Given]?

        public struct Given: Decodable, Hashable, Sendable {
            public var command: String
            public var secrets: [String]
        }
    }

    public struct File: Decodable, Hashable, Sendable {
        public var op: Word<FileOp>
        public var path: String
        public var write: Write?
    }

    /// What a write does to a text.
    public struct Write: Decodable, Hashable, Sendable {
        public var new: Bool
        /// Whether nothing is in it afterwards.
        public var empty: Bool
        public var added: Int
        public var removed: Int
        public var diff: [DiffLine]
        /// How many changed lines aren't in it.
        public var more: Int
    }

    public struct NewCard: Decodable, Hashable, Sendable {
        public var project: String
        public var title: String
        public var description: String?
        public var labels: [String]?
        public var priority: Word<CardPriority>?
        /// What it starts, if it's put in Ready.
        public var ready: Ready?

        public struct Ready: Decodable, Hashable, Sendable {
            public var assignee: String
            /// `a run of developer`, or `workflow feature`.
            public var starts: String
        }
    }

    public struct Comment: Decodable, Hashable, Sendable {
        public var card: Int
        public var text: String
    }

    public struct Move: Decodable, Hashable, Sendable {
        public var card: Int
        public var project: String
        public var from: ColumnInfo
        public var to: ColumnInfo
        public var title: String
        public var description: String?
        public var labels: [String]?
        public var priority: Word<CardPriority>
        public var assignee: Actor?
        /// Never left out, so that one that starts work never passes for one
        /// that starts none.
        public var starts: [Start]
        public var setsOff: [SetsOff]?
        public var tainted: Bool?
    }

    /// Work on a card that a yes starts.
    public struct Start: Decodable, Hashable, Sendable {
        public var card: Int
        public var title: String
        public var bot: String
        public var starts: String
        /// The cards it still waits for.
        public var after: [Int]?
    }

    /// A routine a yes sets off.
    public struct SetsOff: Decodable, Hashable, Sendable {
        public var routine: String
        public var starts: String
    }

    public struct Edit: Decodable, Hashable, Sendable {
        public var card: Int
        public var project: String
        public var title: String
        public var newTitle: String?
        public var description: Write?
        public var labels: Was<[String]>?
        public var priority: Was<Word<CardPriority>>?
        public var assignee: Was<Actor?>?
    }

    /// A field as it is, and as it would be.
    public struct Was<Value: Decodable & Hashable & Sendable>: Decodable, Hashable, Sendable {
        public var was: Value
        public var now: Value
    }

    /// A tool of a server you connected.
    public struct Tool: Decodable, Hashable, Sendable {
        public var server: String
        public var tool: String
        /// JSON.
        public var arguments: String
    }
}

extension Ask.Target: Decodable {
    private enum Keys: String, CodingKey {
        case kind
    }

    public init(from decoder: any Decoder) throws {
        let kind = try decoder.container(keyedBy: Keys.self).decode(String.self, forKey: .kind)
        self =
            switch kind {
            case "command": .command(try Ask.Command(from: decoder))
            case "file": .file(try Ask.File(from: decoder))
            case "card": .card(try Ask.NewCard(from: decoder))
            case "comment": .comment(try Ask.Comment(from: decoder))
            case "move": .move(try Ask.Move(from: decoder))
            case "edit": .edit(try Ask.Edit(from: decoder))
            case "tool": .tool(try Ask.Tool(from: decoder))
            default: .other(kind)
            }
    }
}
