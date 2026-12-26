/// Something that waits for the person.
public struct ApprovalInfo: Decodable, Hashable, Sendable {
    public var id: Int
    public var run: Int?
    /// A bot's id, or `forge`.
    public var requestedBy: String
    /// The place it arose in, as a run's. None for what's nobody's place,
    /// such as a changed file.
    public var channel: String?
    public var ask: Ask
    public var createdAtMs: Int
}

/// As much of an ask as a list says of it. It answers nothing: the screens
/// that show an ask whole, and read it strictly, come with milestone I3
/// (docs/spec-ios.md §6.7).
public enum Ask: Hashable, Sendable {
    case permission(Target)
    case budget
    case gate
    /// The bot it would start.
    case runStart(bot: String)
    /// The bot's few words for what it asks.
    case question(about: String)
    /// Whether a card whose work ended by itself is done.
    case done(Done)
    /// Any other kind, one this app doesn't know too, by its word.
    case other(String)

    public struct Done: Decodable, Hashable, Sendable {
        /// Its number.
        public var card: Int
        /// The workflow it has gone through. None if a run of its bot ended.
        public var workflow: String?
        /// Why its work didn't come in on your last yes.
        public var missed: Missed?

        public struct Missed: Decodable, Hashable, Sendable {
            /// Twice in a row, so you're asked whether to try again.
            public var again: Bool
        }
    }

    public enum Target: Hashable, Sendable {
        case command
        case file(Word<FileOp>)
        /// A card to make, comment on, move or edit.
        case card
        case tool
        case other(String)
    }
}

extension Ask: Decodable {
    private enum Keys: String, CodingKey {
        case kind, target, bot, about
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: Keys.self)
        switch try container.decode(String.self, forKey: .kind) {
        case "permission": self = .permission(try container.decode(Target.self, forKey: .target))
        case "budget": self = .budget
        case "gate": self = .gate
        case "run_start": self = .runStart(bot: try container.decode(String.self, forKey: .bot))
        case "question": self = .question(about: try container.decode(String.self, forKey: .about))
        case "done": self = .done(try Done(from: decoder))
        case let kind: self = .other(kind)
        }
    }
}

extension Ask.Target: Decodable {
    private enum Keys: String, CodingKey {
        case kind, op
    }

    public init(from decoder: any Decoder) throws {
        let container = try decoder.container(keyedBy: Keys.self)
        switch try container.decode(String.self, forKey: .kind) {
        case "command": self = .command
        case "file": self = .file(try container.decode(Word<FileOp>.self, forKey: .op))
        case "card", "comment", "move", "edit": self = .card
        case "tool": self = .tool
        case let kind: self = .other(kind)
        }
    }
}
