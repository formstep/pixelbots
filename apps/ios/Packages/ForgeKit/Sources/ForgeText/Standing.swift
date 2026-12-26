import ForgeWire

/// How something stands: always a word, and a mark beside it when the app
/// knows the word (docs/spec-ios.md §4.9).
public struct Standing: Hashable, Sendable {
    public enum Mark: Hashable, Sendable {
        /// A tray: it has come in and waits for you.
        case asks
        /// `●`
        case goes
        /// `■`
        case stopped
        /// `×`
        case failed
        /// `✓`
        case done
        /// `!`
        case warns
    }

    public enum Tone: Hashable, Sendable {
        case accent, good, muted, bad
    }

    public var mark: Mark?
    public var word: String
    public var tone: Tone

    init(_ mark: Mark?, _ word: String, _ tone: Tone) {
        self.mark = mark
        self.word = word
        self.tone = tone
    }

    /// Whether its bot is at work, and its spark turns.
    public var isWorking: Bool { self == .working }

    /// A word a newer Forge sent, as it is.
    static func unknown(_ word: String) -> Standing {
        Standing(nil, inALine(word), .muted)
    }

    private static let queued = Standing(.goes, "queued", .muted)
    private static let working = Standing(.goes, "working", .good)
    public static let asksYou = Standing(.asks, "asks you", .accent)
    /// A card whose work ended by itself: it waits for your word that it's
    /// done.
    public static let finished = Standing(.asks, "finished", .accent)
    /// And one whose work didn't come in on it, twice in a row.
    public static let didntComeIn = Standing(.asks, "didn't come in", .accent)
    private static let interrupted = Standing(.stopped, "interrupted", .bad)

    /// How a bot stands. None when it's idle: its description stands there.
    public static func of(bot status: Word<BotStatus>) -> Standing? {
        switch status {
        case .known(.idle): nil
        case .known(.queued): queued
        case .known(.running): working
        case .known(.waiting): asksYou
        case .known(.interrupted): interrupted
        case .other(let word): unknown(word)
        }
    }

    public static func of(run status: Word<RunStatus>, waits reason: Word<WaitReason>?) -> Standing
    {
        switch status {
        case .known(.queued): queued
        case .known(.running): working
        case .known(.waiting): of(waits: reason)
        case .known(.proposed): asksYou
        case .known(.completed): Standing(.done, "done", .muted)
        case .known(.failed): Standing(.failed, "failed", .bad)
        case .known(.cancelled): Standing(.stopped, "stopped", .bad)
        case .known(.rejected): Standing(.stopped, "not started", .bad)
        case .known(.suspended): Standing(.stopped, "paused", .bad)
        case .known(.interrupted): interrupted
        case .other(let word): unknown(word)
        }
    }

    private static func of(waits reason: Word<WaitReason>?) -> Standing {
        switch reason {
        case nil, .known(.permission), .known(.gate), .known(.budget), .known(.you): asksYou
        // Another bot's answer, not yours.
        case .known(.question): working
        case .known(.provider): Standing(.asks, "waits for Claude", .accent)
        case .known(.start): Standing(.failed, "Claude Code doesn't start", .bad)
        case .other(let word): unknown(word)
        }
    }

    public static func of(routine status: Word<RoutineSwitch>) -> Standing {
        switch status {
        case .known(.on): Standing(nil, "on", .muted)
        case .known(.off): Standing(nil, "off", .muted)
        case .known(.tripped): Standing(.failed, "off after failing", .bad)
        case .other(let word): unknown(word)
        }
    }

    /// How a factory stands. None when it's loaded.
    public static func of(factory: FactorySummary) -> Standing? {
        switch factory.state {
        case .known(.ok): nil
        case .known(.degraded):
            Standing(.warns, factory.problem.map(flowing) ?? "not loaded", .bad)
        case .other(let word): unknown(word)
        }
    }
}

extension Word<RunStatus> {
    /// Whether nothing more comes of a run. A word the app doesn't know is
    /// taken as going on, so the run is still shown.
    var isEnd: Bool {
        switch self {
        case .known(.completed), .known(.failed), .known(.cancelled), .known(.rejected): true
        case .known(.proposed), .known(.queued), .known(.running), .known(.waiting),
            .known(.suspended), .known(.interrupted), .other:
            false
        }
    }
}

extension RunSummary {
    public var standing: Standing {
        Standing.of(run: status, waits: waitReason)
    }

    public var hasEnded: Bool { status.isEnd }

    /// Queued, running or waiting.
    public var isActive: Bool {
        [.known(.queued), .known(.running), .known(.waiting)].contains(status)
    }
}
