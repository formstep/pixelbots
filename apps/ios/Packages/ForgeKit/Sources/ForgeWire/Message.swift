/// A message of `channel.history`.
public struct MessageInfo: Decodable, Hashable, Sendable {
    /// Its number within the factory. Older ones are asked for by it.
    public var seq = 0
    public var id = ""
    /// The place it's in.
    public var channel = ""
    /// `you`, or a bot's id.
    public var author: String
    public var authorKind: Word<AuthorKind>
    public var text: String
    public var tsMs = 0
    /// The run that wrote it, for a bot's reply and a notice of a run.
    public var runId: String?
    /// A bot's reply's number in its run, as on the pieces it came in.
    public var reply: Int?
    /// What a notice of Forge's is about, if it's about an ask.
    public var approval: ApprovalNotice?
    /// How that ask ended, including for old history. None while waiting or
    /// when the ask is gone; neither is evidence that it was answered.
    public var ended: AskEnded?

    public init(seq: Int = 0, id: String = "", channel: String = "", author: String,
                authorKind: Word<AuthorKind>, text: String, tsMs: Int = 0,
                runId: String? = nil, reply: Int? = nil, approval: ApprovalNotice? = nil) {
        (self.seq, self.id, self.channel, self.author, self.authorKind) = (seq, id, channel, author, authorKind)
        (self.text, self.tsMs, self.runId, self.reply, self.approval) = (text, tsMs, runId, reply, approval)
    }
}

public enum AuthorKind: String, Sendable, CaseIterable {
    case you, bot, forge
    /// What a command you ran printed. It's yours, on the Mac.
    case shell
}

/// On the wire `{ "asks": { … } }` or `{ "answers": { … } }`.
public struct ApprovalNotice: Decodable, Hashable, Sendable {
    public struct Asked: Decodable, Hashable, Sendable {
        public var id: Int
        /// Forge's words for it.
        public var what: String
    }

    /// The ask, if it asks you. None is anything else, as your answer.
    public var asks: Asked?
    public struct Answered: Decodable, Hashable, Sendable {
        public var id: Int
    }
    /// Lets a local acknowledgment yield to the durable chat line.
    public var answers: Answered?
}

/// What posting a message would start, without posting it.
public struct PostPreview: Decodable, Hashable, Sendable {
    /// Whether it names anyone.
    public var mentioned: Bool
    /// Where it goes: a message that names a card may go there.
    public var channel: String
    public var runs: [PlannedRun]
    /// What comes of it that no run says, in Forge's words.
    public var note: String?
    public var unknownMentions: [String]
}

public struct PlannedRun: Decodable, Hashable, Sendable {
    public var bot: String
    /// The card whose work it would start.
    public var card: Int?
}

public struct PostResult: Decodable, Hashable, Sendable {
    /// It, in the place it went to.
    public var message: MessageInfo
    /// The runs it started.
    public var runs: [RunSummary]
    public var note: String?
}
