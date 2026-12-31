import ForgeWire

// What goes on in a factory, by the Mac's own rules: a port of
// crates/forge/src/tui/factory/overview.rs (docs/spec-ios.md §5.9). A group
// with nothing in it isn't listed, and nothing is listed twice.

public struct Overview: Hashable, Sendable {
    public enum Kind: String, Hashable, Sendable {
        case look = "Needs a look"
        case now = "Now"
        case next = "Next"
        case lately = "Done lately"
    }

    public enum Line: Hashable, Sendable {
        /// The day's tokens are used.
        case spent
        case failed(RunSummary)
        /// A routine that's off after failing.
        case tripped(RoutineInfo)
        case going(RunSummary)
        case due(RoutineInfo, atMs: Int)
        case ended(RunSummary)
    }

    public struct Group: Hashable, Sendable {
        public var kind: Kind
        public var lines: [Line]
        /// How many it leaves to the page that lists them all.
        public var more: Int
    }

    public var groups: [Group]

    /// How many need a look.
    public var lookingFor: Int {
        groups.first { $0.kind == .look }.map { $0.lines.count + $0.more } ?? 0
    }

    /// Whether the day's tokens are used.
    public var isSpent: Bool {
        groups.contains { $0.lines.contains(.spent) }
    }

    private static let hour = 3_600_000
    private static let failedFor = 72 * hour
    private static let lately = 24 * hour

    public init(
        runs: [RunSummary], routines: RoutineList?, usage: UsageSummary?, at moment: Moment
    ) {
        let all = routines?.routines ?? []
        let tripped = all.filter { $0.switch == .known(.tripped) }
        let isSpent = usage.map { Self.isSpent($0, at: moment) } ?? false
        let (failed, lately) = Self.ended(runs, tripped: Set(tripped.map(\.name)), at: moment)
        let due = Self.due(routines, spent: isSpent, at: moment)

        // The most of each are the Mac's: what's spent and what tripped
        // always show beside the runs that failed.
        var look = Self.first(8, of: failed.map(Line.failed), .look)
        look.lines = (isSpent ? [.spent] : []) + look.lines + tripped.map(Line.tripped)
        groups = [
            look,
            Self.first(12, of: Self.going(runs).map(Line.going), .now),
            Self.first(5, of: due, .next),
            Self.first(8, of: lately.map(Line.ended), .lately),
        ].filter { !$0.lines.isEmpty }
    }

    private static func first(_ most: Int, of lines: [Line], _ kind: Kind) -> Group {
        Group(kind: kind, lines: Array(lines.prefix(most)), more: max(0, lines.count - most))
    }

    /// Whether the day's tokens are used. What was read of a day that's over
    /// says nothing of this one.
    static func isSpent(_ usage: UsageSummary, at moment: Moment) -> Bool {
        let ofToday = usage.week.last.map { moment.isSameDay($0.fromMs, moment.ms) } ?? true
        return ofToday && usage.today.tokens >= usage.dailyTokens
    }

    /// Those at work in the order they were made, so that a new one moves
    /// none of them, then those that were left, the newest first.
    private static func going(_ runs: [RunSummary]) -> [RunSummary] {
        let going = runs.filter { !$0.hasEnded }.sorted { $0.number > $1.number }
        return going.filter(\.isActive).reversed() + going.filter { !$0.isActive }
    }

    private static func ended(
        _ runs: [RunSummary], tripped: Set<String>, at moment: Moment
    ) -> (failed: [RunSummary], lately: [RunSummary]) {
        let ended = runs.filter(\.hasEnded).sorted {
            ($0.updatedAtMs, $0.number) > ($1.updatedAtMs, $1.number)
        }
        var failed: [RunSummary] = []
        var lately: [RunSummary] = []
        for run in ended {
            let ago = moment.ms - run.updatedAtMs
            let again = runs.contains { $0.number > run.number && isSameWork(run, $0) }
            if run.status == .known(.failed), ago < failedFor, !again {
                // A routine that switched itself off says so of its runs.
                if !(run.routine.map(tripped.contains) ?? false) {
                    failed.append(run)
                }
            } else if ago < Self.lately {
                lately.append(run)
            }
        }
        return (failed, lately)
    }

    /// Whether two runs of a bot are tries at the same work: a card's, a
    /// routine's, or what's asked for in one channel.
    private static func isSameWork(_ a: RunSummary, _ b: RunSummary) -> Bool {
        guard a.bot == b.bot, a.card == b.card else { return false }
        if a.card != nil { return true }
        guard a.routine == b.routine else { return false }
        return a.routine != nil || a.channel == b.channel
    }

    /// The routines a schedule starts next, the first one first: none that's
    /// off, while all are paused, on a Mac that doesn't run them, or today
    /// once the tokens are used.
    private static func due(_ list: RoutineList?, spent: Bool, at moment: Moment) -> [Line] {
        guard let list, list.here, list.pausedAtMs == nil else { return [] }
        let due = list.routines.compactMap { routine in
            routine.switch == .known(.on) ? routine.nextMs.map { (routine, $0) } : nil
        }
        return
            due
            .filter { !spent || !moment.isSameDay($0.1, moment.ms) }
            .sorted { ($0.1, $0.0.name) < ($1.1, $1.0.name) }
            .map { Line.due($0.0, atMs: $0.1) }
    }
}

/// What a run is for: its card, the routine that started it, or what it was
/// asked.
public enum Work: Hashable, Sendable {
    /// A card, by its title where that's known.
    case card(Int, title: String?)
    case words(String)

    public init(_ run: RunSummary, _ leader: Leader) {
        if let card = run.card {
            self = .card(card, title: run.cardTitle.map(inALine))
        } else if let routine = run.routine {
            self = .words(inALine(routine))
        } else if let asked = Self.asked(run) {
            self = .words(asked)
        } else {
            self = .words("from \(leader.chat(run.channel))")
        }
    }

    /// The first line of what it was asked, without the name of the bot it
    /// was asked of.
    private static func asked(_ run: RunSummary) -> String? {
        guard var asked = run.asked?.trimmingPrefix(while: \.isWhitespace) else { return nil }
        let rest = asked.trimmingPrefix("@\(run.bot)")
        if rest.count < asked.count, rest.first?.isWhitespace ?? false {
            asked = rest.trimmingPrefix(while: \.isWhitespace)
        }
        let first = asked.split(whereSeparator: \.isNewline).first
        return first.map { flowing(String($0)) }
    }
}

extension RunSummary {
    /// `qa failed: playwright exited 1`
    public var failure: String {
        let why = error.map(flowing) ?? ""
        return "\(inALine(bot)) failed" + (why.isEmpty ? "" : ": \(why)")
    }

    /// What came of a run that's done: the first sentence its bot said of it.
    /// None where it said none, as with code alone, and of a run that ended
    /// otherwise.
    public var outcome: String? {
        guard status == .known(.completed), let said else { return nil }
        return gist(said)
    }
}

/// The first line of `text` that has words, as it's written.
func start(of text: String) -> String? {
    let lines = text.split(whereSeparator: \.isNewline).lazy.map { flowing(String($0)) }
    return lines.first { !$0.isEmpty }
}

extension RoutineInfo {
    /// What it starts: `reviewer`, `workflow heal`.
    public var starts: String {
        switch action {
        case .bot(let bot): inALine(bot)
        case .workflow(let workflow): "workflow \(inALine(workflow))"
        case .other(let kind): inALine(kind)
        }
    }
}
