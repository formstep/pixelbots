public struct RunSummary: Decodable, Hashable, Sendable {
    public var number: Int
    /// What its messages call it.
    public var id = ""
    public var bot: String
    /// The place it's in: `all`, a project's name, a bot's chat as `@qa`, or
    /// a card as `#62`.
    public var channel: String
    public var status: Word<RunStatus>
    public var standing: Word<Stands>
    public var createdAtMs: Int
    public var updatedAtMs: Int
    public var error: String?
    public var card: Int?
    /// Only `run.list` says it.
    public var cardTitle: String?
    public var routine: String?
    /// How the message that asked for it begins.
    public var asked: String?
    /// How the last thing its bot wrote begins.
    public var said: String?
    public var tokensIn: Int?
    public var tokensOut: Int?
    /// What it read from outside, by which it may be misled.
    public var taintSources: [String]?
}

/// What `run.get` says of a run.
public struct RunDetail: Decodable, Hashable, Sendable {
    public var run: RunSummary
    public var steps: [StepInfo]
}

public struct StepInfo: Decodable, Hashable, Sendable {
    public var kind: Word<StepKind>
    /// The tool it ran, if it's a call of one.
    public var tool: String?
    public var status: Word<StepStatus>
    public var finishedAtMs: Int?
    /// Its line in the journal: `read_file src/lib.rs`.
    public var summary: String?
}

public enum StepKind: String, Sendable, CaseIterable {
    case modelCall = "model_call"
    case toolCall = "tool_call"
}

public enum StepStatus: String, Sendable, CaseIterable {
    case started, finished, failed, unknown
}
