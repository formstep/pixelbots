import ForgeWire

/// How something stands: always a word, and a mark beside it when the app
/// knows the word (docs/spec-ios.md §4.9).
public struct Standing: Hashable, Sendable {
    public enum Mark: Hashable, Sendable {
        /// An empty field: you go on here.
        case asks
        /// Tiles that move: a bot is at it.
        case works
        /// `●`
        case goes
        /// `■`
        case stopped
        /// A block broken in two.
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

    /// A word a newer Forge sent, as it is.
    static func unknown(_ word: String) -> Standing {
        Standing(nil, inALine(word), .muted)
    }

    public static let working = Standing(.works, "working", .good)
    public static let asksYou = Standing(.asks, "needs you", .accent)
    /// A run that ended by itself, and a card in Done.
    public static let done = Standing(.done, "done", .muted)
    public static let failed = Standing(.failed, "failed", .bad)

    /// A limit of Claude's from 90% on, and at 100%.
    public static let nearlyUsed = Standing(.warns, "nearly used", .bad)
    public static let reached = Standing(.warns, "reached", .bad)

    /// A card whose work comes in, after the one that comes in before it.
    static func comesIn(after card: Int?) -> Standing {
        Standing(.goes, "comes in" + (card.map { " after #\($0)" } ?? ""), .good)
    }

    /// The mark, the word and the color of how forged says something stands.
    package static func of(_ word: Word<Stands>) -> Standing {
        switch word {
        case .known(.queued): Standing(.goes, "queued", .muted)
        case .known(.working): working
        case .known(.asksYou): asksYou
        case .known(.canGoOn): Standing(.asks, "can go on", .accent)
        // A limit of Claude's is reached: nothing you could do about it.
        case .known(.waitsForClaude): Standing(nil, "waits for Claude", .muted)
        case .known(.notStarting): Standing(.failed, "Claude Code doesn't start", .bad)
        // A card whose work ended by itself: it waits for your word that
        // it's done.
        case .known(.finished): Standing(.asks, "finished", .accent)
        case .known(.failed): failed
        case .known(.stopped): Standing(.stopped, "stopped", .bad)
        case .known(.notStarted): Standing(.stopped, "not started", .bad)
        case .known(.paused): Standing(.stopped, "paused", .bad)
        case .known(.interrupted): Standing(.stopped, "interrupted", .bad)
        case .known(.waitsForCards): Standing(nil, "waits for cards", .muted)
        case .known(.needsABot): Standing(nil, "needs a bot", .muted)
        case .known(.onNoBranch): Standing(.warns, "can't start", .bad)
        case .known(.comingIn): comesIn(after: nil)
        case .known(.didntComeIn): Standing(.asks, "didn't come in", .accent)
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

// The two orders of what a bot works on. A new state needs its place in both.

extension Word<Stands> {
    /// Which of several things a bot works on its row in the list says: what
    /// needs you is first. None for what's over, and for a card nothing works
    /// on yet.
    public var turnOnBotsRow: Int? {
        switch self {
        case .known(.asksYou): 0
        case .known(.finished), .known(.didntComeIn): 1
        case .known(.canGoOn): 2
        case .known(.notStarting), .known(.onNoBranch): 3
        case .known(.failed): 4
        case .known(.working): 5
        case .known(.comingIn): 6
        case .known(.queued): 7
        case .known(.waitsForClaude): 8
        case .known(.paused), .known(.interrupted), .other: 9
        case .known(.stopped), .known(.notStarted), .known(.waitsForCards), .known(.needsABot): nil
        }
    }
}

extension CardInfo {
    /// Where one that isn't done comes on its bot's page: what goes on (0),
    /// what stopped or is finished, what waits, the backlog.
    public var turnOnBotsPage: Int {
        switch standing {
        case .known(.working), .known(.asksYou), .known(.canGoOn), .known(.queued),
            .known(.waitsForClaude), .known(.notStarting), .known(.comingIn):
            0
        case .known(.finished), .known(.didntComeIn), .known(.failed), .known(.stopped),
            .known(.notStarted), .known(.paused), .known(.interrupted), .other:
            1
        case .known(.onNoBranch): 2
        case nil, .known(.waitsForCards), .known(.needsABot): column == .known(.backlog) ? 3 : 2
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

extension BotInfo {
    /// None when it's idle: its description stands there.
    public var state: Standing? { standing.map(Standing.of) }
}

extension CardInfo {
    /// None when its column says it, and when another word of its row does:
    /// `no bot yet`, `waits for #83`.
    public var state: Standing? {
        switch standing {
        case nil, .known(.waitsForCards), .known(.needsABot): nil
        case .known(.comingIn): .comesIn(after: coming?.after)
        case let standing?: .of(standing)
        }
    }
}

extension RunSummary {
    /// One that ended by itself is done. It's the card that's finished then,
    /// and waits for your word.
    public var state: Standing {
        standing == .known(.finished) ? .done : .of(standing)
    }

    public var hasEnded: Bool { status.isEnd }

    /// Queued, running or waiting.
    public var isActive: Bool {
        [.known(.queued), .known(.running), .known(.waiting)].contains(status)
    }
}
