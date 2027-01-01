import Foundation

/// The methods the app calls. Each is on the list of what a phone may call
/// (docs/spec-relay.md §5.4); a test holds this file against the fixtures,
/// which have a result of each.
public enum Method: String, Sendable, CaseIterable {
    case hello = "session.hello"
    case ping = "session.ping"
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
    case approvalResolve = "approval.resolve"
    case questionAnswer = "question.answer"
    case boardList = "board.list"
    case boardShow = "board.show"
    case cardShow = "card.show"
    case routineList = "routine.list"
    case routineHistory = "routine.history"
    case usageSummary = "usage.summary"
    case usageLimits = "usage.limits"
    case settingsGet = "settings.get"
    case resultList = "result.list"
    case resultPicture = "result.picture"
    case factoryWorkState = "factory.work_state"
    case factoryPause = "factory.pause"
    case factoryResume = "factory.resume"

    /// Whether it changes something on the Mac.
    public var isWrite: Bool {
        switch self {
        case .channelPost, .runCancel, .approvalResolve, .questionAnswer, .factoryPause,
            .factoryResume:
            true
        case .hello, .ping, .factoryList, .subscribe, .botList, .projectList, .channelHistory,
            .channelPreview, .runList, .runGet, .approvalList, .boardList, .boardShow, .cardShow,
            .routineList, .routineHistory, .usageSummary, .usageLimits, .settingsGet, .resultList,
            .resultPicture, .factoryWorkState:
            false
        }
    }
}

/// forged's answer to a call it didn't take.
public struct RpcError: Error, Decodable, Hashable, Sendable {
    /// Which end is too old for the other.
    public enum End: String, Sendable, CaseIterable {
        case app, mac
    }

    /// Why a phone wasn't paired (docs/spec-relay.md §4.5).
    public enum Unpaired: String, Sendable, CaseIterable {
        case badCode = "bad_code"
        case refused
        case notConfirmed = "not_confirmed"
    }

    /// What keeps a project or a bot from being deleted (ADR 71).
    public enum InTheWay: String, Sendable, CaseIterable {
        /// A run of a workflow, a bot's run and an ask, of either.
        case workflow, run, asks
        // Of a project.
        case main, uncommitted
        case comesIn = "comes_in"
        // Of a bot: what the factory's files say of it.
        case lead, routine, policy, references
        case workflowFile = "workflow_file"
    }

    /// All the factory files that name a bot, grouped without truncation.
    public struct References: Decodable, Hashable, Sendable {
        public var routines: [String]
        public var workflows: [String]
        public var policies: [String]

        public init(routines: [String], workflows: [String], policies: [String]) {
            (self.routines, self.workflows, self.policies) = (routines, workflows, policies)
        }
    }

    public var code: Int
    /// forged's own words, which are shown.
    public var message: String
    /// Only of a `versionMismatch`.
    public var update: Word<End>?
    /// Only of a pairing that's `forbidden`.
    public var why: Word<Unpaired>?
    /// The relay whose pass `phone.pair.start` needs.
    public var needsPassFor: String?
    /// Only of a project or a bot that can't be deleted.
    public var inTheWay: Word<InTheWay>?
    /// The card whose work comes in, or can't be committed, where that's in
    /// the way.
    public var card: Int?
    /// The routine, workflow or policy that names the bot, where that's in
    /// the way.
    public var name: String?
    /// Every reference when more than one file names the bot.
    public var references: References?

    /// Whether the answer would be longer than a phone may be sent
    /// (`error_code::TOO_LONG`): less of the same may fit.
    public var isTooLong: Bool { code == 10 }

    public init(
        code: Int, message: String, update: Word<End>? = nil, why: Word<Unpaired>? = nil,
        inTheWay: Word<InTheWay>? = nil
    ) {
        (self.code, self.message, self.update, self.why) = (code, message, update, why)
        self.inTheWay = inTheWay
    }

    public init(from decoder: any Decoder) throws {
        let fields = try decoder.container(keyedBy: CodingKeys.self)
        code = try fields.decode(Int.self, forKey: .code)
        message = try fields.decode(String.self, forKey: .message)
        // What else an error holds is its own, in a shape of its own.
        let details = try? fields.decode(Details.self, forKey: .data)
        (update, why) = (details?.update, details?.why)
        needsPassFor = details?.needsPassFor
        (inTheWay, card, name) = (details?.inTheWay, details?.card, details?.name)
        references = details?.references
    }

    private enum CodingKeys: CodingKey {
        case code, message, data
    }

    private struct Details: Decodable {
        var update: Word<End>?
        var why: Word<Unpaired>?
        var needsPassFor: String?
        var inTheWay: Word<InTheWay>?
        var card: Int?
        var name: String?
        var references: References?
    }

    /// It's done already, or nobody knows whether it was.
    public static let conflict = 4
    public static let versionMismatch = 1
    public static let invalidFactory = 3
    public static let forbidden = 7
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

/// For `run.list`.
public struct RunsParams: Codable, Hashable, Sendable {
    public var factory: String
    public var limit: Int

    public init(factory: String, limit: Int) {
        self.factory = factory
        self.limit = limit
    }
}

/// For `approval.list`.
public struct ApprovalsParams: Codable, Hashable, Sendable {
    public var factory: String
    /// Also those that were answered.
    public var all: Bool
    public var limit: Int

    public init(factory: String, all: Bool = false, limit: Int) {
        (self.factory, self.all, self.limit) = (factory, all, limit)
    }
}

/// For `approval.get`.
public struct ApprovalParams: Codable, Hashable, Sendable {
    public var factory: String
    public var id: Int

    public init(factory: String, id: Int) {
        self.factory = factory
        self.id = id
    }
}

/// For `approval.resolve`.
public struct AnswerParams: Codable, Hashable, Sendable {
    /// All that a phone can answer (docs/spec-relay.md §6).
    public enum Answer: String, Codable, Sendable, CaseIterable {
        case once, deny
    }

    public var factory: String
    public var id: Int
    public var answer: Answer
    /// Why not, or what's missing.
    public var words: String?
    public var requestId: String
    /// None for an answer that needs no Face ID.
    public var signed: Signed?

    public init(
        factory: String, id: Int, answer: Answer, words: String? = nil, requestId: UUID,
        signed: Signed? = nil
    ) {
        (self.factory, self.id, self.answer) = (factory, id, answer)
        (self.words, self.requestId, self.signed) = (words, requestId.onTheWire, signed)
    }

    /// What was on the screen, and the signature of the answer to it.
    public struct Signed: Codable, Hashable, Sendable {
        public var shown: String
        /// Base64 of the DER.
        public var signature: String

        public init(shown: String, signature: Data) {
            (self.shown, self.signature) = (shown, signature.base64EncodedString())
        }
    }
}

/// For `question.answer`: a choice or your words, one of the two.
public struct ReplyParams: Codable, Hashable, Sendable {
    public var factory: String
    public var id: Int
    /// The first is 1.
    public var choice: Int?
    public var text: String?
    /// A phone's has one, as every write of it.
    public var requestId: String?

    public init(factory: String, id: Int, choice: Int, requestId: UUID? = nil) {
        (self.factory, self.id, self.choice) = (factory, id, choice)
        self.requestId = requestId?.onTheWire
    }

    public init(factory: String, id: Int, text: String, requestId: UUID? = nil) {
        (self.factory, self.id, self.text) = (factory, id, text)
        self.requestId = requestId?.onTheWire
    }
}

/// For `routine.history`.
public struct RoutineParams: Codable, Hashable, Sendable {
    public var factory: String
    public var name: String
    public var limit: Int

    public init(factory: String, name: String, limit: Int) {
        (self.factory, self.name, self.limit) = (factory, name, limit)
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
    public var onTheWire: String { uuidString.lowercased() }
}

public struct CardParams: Codable, Hashable, Sendable {
    public var factory: String
    public var number: Int

    public init(factory: String, number: Int) {
        self.factory = factory
        self.number = number
    }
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

/// The answer to `session.ping`.
public struct Pong: Decodable, Hashable, Sendable {
    /// The Mac's clock.
    public var nowMs: Int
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
