/// One of a list of words, or a word a newer Forge sends that this app
/// doesn't know: that one is kept, to be shown as it is (docs/spec-ios.md
/// §4.7).
public enum Word<Known>: Hashable, Sendable
where Known: RawRepresentable<String> & Hashable & Sendable {
    case known(Known)
    case other(String)

    public init(_ text: String) {
        self = Known(rawValue: text).map(Word.known) ?? .other(text)
    }

    public var text: String {
        switch self {
        case .known(let known): known.rawValue
        case .other(let text): text
        }
    }
}

extension Word: Codable {
    public init(from decoder: any Decoder) throws {
        self.init(try decoder.singleValueContainer().decode(String.self))
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.singleValueContainer()
        try container.encode(text)
    }
}

/// How a run, a bot or a card stands, as forged works it out
/// (docs/spec-ios.md §4.9). The last five are a card's alone.
public enum Stands: String, Sendable, CaseIterable {
    case queued, working
    case asksYou = "asks_you"
    /// Your Claude limit has reset, and it goes on once you say so.
    case canGoOn = "can_go_on"
    case waitsForClaude = "waits_for_claude"
    /// Claude Code was started and says nothing.
    case notStarting = "not_starting"
    case finished, failed, stopped
    /// You said no to it before it began.
    case notStarted = "not_started"
    case paused, interrupted
    case waitsForCards = "waits_for_cards"
    case needsABot = "needs_a_bot"
    /// It can't start: your checkout is on no branch.
    case onNoBranch = "on_no_branch"
    /// Its work comes into your branch.
    case comingIn = "coming_in"
    /// Its work didn't come in twice, and you say what now.
    case didntComeIn = "didnt_come_in"
}

public enum RunStatus: String, Sendable, CaseIterable {
    case proposed, queued, running, waiting, completed, failed, cancelled, rejected
    case suspended, interrupted
}

public enum RoutineSwitch: String, Sendable, CaseIterable {
    case on, off, tripped
}

public enum FactoryState: String, Sendable, CaseIterable {
    case ok, degraded
}

public enum CardColumn: String, Sendable, CaseIterable {
    case backlog, ready
    case inProgress = "in_progress"
    case review, done
}

public enum CardPriority: String, Sendable, CaseIterable {
    case low, normal, high, urgent
}

public enum FileOp: String, Sendable, CaseIterable {
    case read, write, delete
}
