/// A stored event: that something changed, and what. Its `data` is forged's
/// log format and not a contract, so it isn't read (docs/spec-ios.md §8.4).
public struct EventRecord: Decodable, Hashable, Sendable {
    public var seq: Int
    public var factory: String
    /// Such as `run.started`.
    public var kind: String
    /// Such as `run:152` or `channel:all`.
    public var subject: String

    public init(seq: Int, factory: String, kind: String, subject: String) {
        self.seq = seq
        self.factory = factory
        self.kind = kind
        self.subject = subject
    }
}

/// A piece of a bot's reply as it's written.
public struct RunDelta: Decodable, Hashable, Sendable {
    public var factory: String
    public var run: Int
    public var runId: String
    public var reply: Int
    public var bot: String
    public var channel: String
    public var text: String

    public init(
        factory: String, run: Int, runId: String, reply: Int, bot: String, channel: String,
        text: String
    ) {
        (self.factory, self.run, self.runId, self.reply) = (factory, run, runId, reply)
        (self.bot, self.channel, self.text) = (bot, channel, text)
    }
}

/// forged's answer to a phone's hello.
public struct Hello: Decodable, Hashable, Sendable {
    /// The Mac's name.
    public var mac: String

    public init(mac: String) {
        self.mac = mac
    }
}
