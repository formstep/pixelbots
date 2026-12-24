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

public enum BotStatus: String, Sendable, CaseIterable {
    case idle, queued, running, waiting, interrupted
}

public enum RunStatus: String, Sendable, CaseIterable {
    case proposed, queued, running, waiting, completed, failed, cancelled, rejected
    case suspended, interrupted
}

public enum WaitReason: String, Sendable, CaseIterable {
    case permission, gate, budget, provider, question, start, you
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
