import Foundation

/// The methods the app calls. Each is on the list of what a phone may call
/// (docs/spec-relay.md §5.4, ADR 42 as ADR 46 changed it); a test reads this
/// file against it.
public enum Method: String, Sendable, CaseIterable {
    case factoryList = "factory.list"
    case subscribe = "session.subscribe"
    case botList = "bot.list"
    case projectList = "project.list"
    case channelHistory = "channel.history"
    case channelPreview = "channel.preview"
    case channelPost = "channel.post"
    case runList = "run.list"
    case runGet = "run.get"
    case runCancel = "run.cancel"
    case approvalList = "approval.list"
    case boardList = "board.list"
    case boardShow = "board.show"
    case cardShow = "card.show"
    case routineList = "routine.list"
    case usageSummary = "usage.summary"
}

/// forged's answer to a call it didn't take.
public struct RpcError: Error, Codable, Hashable, Sendable {
    public var code: Int
    /// forged's own words, which are shown.
    public var message: String

    public init(code: Int, message: String) {
        self.code = code
        self.message = message
    }

    public static let invalidFactory = 3
}

public struct NoParams: Codable, Hashable, Sendable {
    public init() {}
}

public struct FactoryParams: Codable, Hashable, Sendable {
    public var factory: String

    public init(factory: String) {
        self.factory = factory
    }
}

/// For `run.list` and `approval.list`.
public struct ListParams: Codable, Hashable, Sendable {
    public var factory: String
    public var limit: Int

    public init(factory: String, limit: Int) {
        self.factory = factory
        self.limit = limit
    }
}

public struct BoardParams: Codable, Hashable, Sendable {
    public var factory: String
    public var project: String

    public init(factory: String, project: String) {
        self.factory = factory
        self.project = project
    }
}

/// The messages of a chat: the newest, or those before one.
public struct HistoryParams: Codable, Hashable, Sendable {
    public var factory: String
    /// The place: a project's name, for one.
    public var channel: String
    /// The number of the message they come before.
    public var before: Int?
    public var limit: Int

    public init(factory: String, channel: String, before: Int? = nil, limit: Int) {
        self.factory = factory
        self.channel = channel
        self.before = before
        self.limit = limit
    }
}

/// For `channel.preview` and `channel.post`.
public struct PostParams: Codable, Hashable, Sendable {
    public var factory: String
    public var channel: String
    public var text: String
    /// What tells one write from another (docs/spec-relay.md §5.5). A preview
    /// writes nothing and has none.
    public var requestId: String?

    public init(factory: String, channel: String, text: String, requestId: UUID? = nil) {
        self.factory = factory
        self.channel = channel
        self.text = text
        self.requestId = requestId?.onTheWire
    }
}

/// For `run.get` and `run.cancel`.
public struct RunParams: Codable, Hashable, Sendable {
    public var factory: String
    public var run: Int
    public var requestId: String?

    public init(factory: String, run: Int, requestId: UUID? = nil) {
        self.factory = factory
        self.run = run
        self.requestId = requestId?.onTheWire
    }
}

extension UUID {
    /// As the Mac wants the id of a write: in lower case.
    fileprivate var onTheWire: String { uuidString.lowercased() }
}

public struct CardParams: Codable, Hashable, Sendable {
    public var factory: String
    public var number: Int

    public init(factory: String, number: Int) {
        self.factory = factory
        self.number = number
    }
}

/// An answer the app has nothing to read of.
public struct Taken: Decodable, Hashable, Sendable {
    public init(from decoder: any Decoder) throws {}
}

public struct SubscribeParams: Codable, Hashable, Sendable {
    public var factory: String
    public var sinceSeq: Int?
    public var deltas: Bool

    public init(factory: String, sinceSeq: Int?, deltas: Bool) {
        self.factory = factory
        self.sinceSeq = sinceSeq
        self.deltas = deltas
    }
}

public struct SubscribeResult: Codable, Hashable, Sendable {
    public var factory: String
    /// The newest stored event when it was subscribed.
    public var lastSeq: Int

    public init(factory: String, lastSeq: Int) {
        self.factory = factory
        self.lastSeq = lastSeq
    }
}
