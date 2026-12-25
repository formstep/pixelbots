/// A message of `channel.history`: as much of it as the row that opens its
/// chat says. The rest comes with the chat (docs/spec-ios.md §5.3).
public struct MessageInfo: Decodable, Hashable, Sendable {
    /// `you`, or a bot's id.
    public var author: String
    public var authorKind: Word<AuthorKind>
    public var text: String
    /// What a notice of Forge's is about, if it's about an ask.
    public var approval: ApprovalNotice?
}

public enum AuthorKind: String, Sendable, CaseIterable {
    case you, bot, forge
    /// What a command you ran printed. It's yours, on the Mac.
    case shell
}

/// On the wire `{ "asks": { … } }` or `{ "answers": { … } }`.
public enum ApprovalNotice: Hashable, Sendable {
    /// It asks you.
    case asks
    /// Anything else, as your answer.
    case other
}

extension ApprovalNotice: Decodable {
    private enum Keys: String, CodingKey {
        case asks
    }

    public init(from decoder: any Decoder) throws {
        self = try decoder.container(keyedBy: Keys.self).contains(.asks) ? .asks : .other
    }
}
