import ForgeWire

// What the page Used says (docs/spec-ios.md §5.9), by the rules of the Mac's
// own page: crates/forge/src/tui/view/factory/limits.rs and usage.rs.

/// The limits, and what Forge does once one resets.
public struct KnownLimits: Hashable, Sendable {
    public var limits: UsageLimits
    /// Whether a run that waits for one goes on by itself. None when that
    /// isn't known: nothing is said of it then.
    public var goesOn: Bool?

    public init(_ limits: UsageLimits, goesOn: Bool? = nil) {
        (self.limits, self.goesOn) = (limits, goesOn)
    }

    /// Whether the Mac is at its first read, and has them in a moment.
    public var isComing: Bool {
        limits.providers.contains { $0.read == nil && $0.unread == nil }
    }
}

/// One provider's limits: `Your Claude limits`.
public struct LimitsPart: Hashable, Sendable {
    public struct Line: Hashable, Sendable {
        /// `week, Fable`
        public var name: String
        /// None once its reset has gone by: nobody knows it then.
        public var percent: Int?
        /// That it's nearly used, or reached.
        public var standing: Standing?
        /// `resets 14:05`
        public var resets: String?

        /// `session, 93 percent, nearly used, resets 14:05`
        public var spoken: String {
            [name, percent.map { "\($0) percent" }, standing?.word, resets]
                .compactMap(\.self).joined(separator: ", ")
        }
    }

    /// What stands in the rows' place.
    public enum Instead: Hashable, Sendable {
        /// The Mac is at its first read.
        case loading
        /// `Claude gives no limits now.`
        case noLimits(String)
    }

    /// `Your Claude limits · as of 10:02`
    public var label: String
    public var lines: [Line] = []
    public var instead: Instead?
    /// What becomes of the runs that wait for a limit.
    public var note: String?
    public var failure: String?
    /// `All your use of Claude counts, also outside Forge.`
    public var about: String?

    /// The one that's nearest its end, of all that are known.
    public static func nearest(_ lines: [Line]) -> Line? {
        lines.filter { $0.percent != nil }.max { ($0.percent ?? 0) < ($1.percent ?? 0) }
    }

    /// How old the numbers get before they say of when they are.
    private static let old = 10 * 60 * 1_000

    /// What's known, and `problem` when asking the Mac failed since. That
    /// isn't said again here if the page `says` it. `plainly` is the
    /// phone's: what waits for a limit is named by its bot, not by its run.
    public static func all(
        _ known: KnownLimits?, problem: String?, says: Bool = false, runs: [RunSummary],
        isAway: Bool, plainly: Bool = false, at moment: Moment
    ) -> [LimitsPart] {
        let parts =
            known?.limits.providers.map {
                LimitsPart($0.name, $0.read, unread: problem ?? $0.unread, isAway: isAway, at: moment)
            } ?? [LimitsPart("Claude", nil, unread: problem, isAway: isAway, at: moment)]
        return parts.map { part in
            var part = part
            if part.lines.contains(where: { $0.standing == .reached }) {
                part.note = waiting(runs, goesOn: known?.goesOn, plainly: plainly)
            }
            if says { part.failure = nil }
            return part
        }
        // Without the Mac nothing is on its way.
        .filter { !($0.isBare || isAway && $0.instead == .loading) }
    }

    private init(
        _ provider: String, _ read: LimitsRead?, unread: String?, isAway: Bool, at moment: Moment
    ) {
        let name = inALine(provider)
        label = "Your \(name) limits"
        about = "All your use of \(name) counts, also outside Forge."
        guard let read else {
            failure = unread.map { "can't be read: \(flowing($0))" }
            if failure == nil { (instead, about) = (.loading, nil) }
            return
        }
        if isAway || unread != nil || moment.ms - read.atMs > Self.old {
            label += " · as of \(moment.when(read.atMs))"
        }
        lines = read.limits.map { Line($0, at: moment) }
        if lines.isEmpty { (instead, about) = (.noLimits("\(name) gives no limits now."), nil) }
        failure = unread.map { "can't be read now: \(flowing($0))" }
    }

    /// Whether only its label is left.
    private var isBare: Bool {
        lines.isEmpty && instead == nil && failure == nil
    }

    /// `plainly` names the bots that wait and no run: a phone shows none.
    private static func waiting(_ runs: [RunSummary], goesOn: Bool?, plainly: Bool) -> String? {
        let waiting = runs.filter { $0.standing == .known(.waitsForClaude) }
        guard let goesOn, let first = waiting.first else { return nil }
        let isOne = waiting.count == 1
        if plainly {
            let bots = Set(waiting.map(\.bot)).count
            let who = bots == 1 ? inALine(first.bot) : "\(bots) bots"
            let does =
                if !goesOn {
                    "Forge asks you whether \(who) \(bots == 1 ? "goes" : "go") on"
                } else {
                    bots == 1 ? "\(who) goes on by itself" : "\(who) go on by themselves"
                }
            return "\(does) once the limit resets."
        }
        let what = isOne ? "run #\(first.number)" : "\(waiting.count) runs"
        let does =
            if !goesOn {
                "Forge asks you about \(what)"
            } else if isOne {
                "Run #\(first.number) goes on by itself"
            } else {
                "\(what) go on by themselves"
            }
        return "\(does) once the limit resets."
    }
}

extension LimitsPart.Line {
    /// What a limit is nearly used from, in percent.
    private static let near = 90

    init(_ limit: UsageLimit, at moment: Moment) {
        name = inALine(limit.name)
        if let resets = limit.resetsAtMs, resets <= moment.ms {
            self.resets = "its reset has passed"
            return
        }
        percent = limit.percent
        standing =
            switch limit.percent {
            case ..<Self.near: nil
            case ..<100: .nearlyUsed
            default: .reached
            }
        resets = limit.resetsAtMs.map { "resets \(moment.when($0))" }
    }
}

/// What the factory's runs used, by day.
public struct UsedDays: Hashable, Sendable {
    public struct Day: Hashable, Sendable {
        /// `Today`, `Wednesday`
        public var name: String
        /// `412k of 2M tokens`, `1.2M`
        public var words: String
        /// `Today, 412 thousand of 2 million tokens`
        public var spoken: String
        public var tokens: Int
    }

    /// How many tokens a day may use; none where the factory's limit is one
    /// that no day reaches.
    public var most: Int?
    /// What a bar as long as can be stands for.
    public var longest: Int { max(days.map(\.tokens).max() ?? 0, most ?? 0, 1) }

    /// A limit this high is how a factory says that it has none.
    private static let noLimit = 100_000_000_000
    /// The newest first.
    public var days: [Day]
    /// How often bots needed you, and what went wrong. Only of today.
    public var facts: [Fact]

    private static let hour = 3_600_000

    public init(_ usage: UsageSummary, at moment: Moment) {
        // What was read of a day that's over says nothing of this one.
        let isOfToday =
            usage.week.last.map { (0..<24 * Self.hour).contains(moment.ms - $0.fromMs) } ?? true
        let past = usage.week.dropLast(isOfToday ? 1 : 0).reversed().map { day in
            // By its noon, so that it's the Mac's day in another time zone.
            Day(
                name: moment.weekday(day.fromMs + 12 * Self.hour), words: shortCount(day.tokens),
                spoken: "\(countAloud(day.tokens)) tokens", tokens: day.tokens)
        }
        let used = usage.today.tokens
        most = usage.dailyTokens < Self.noLimit ? usage.dailyTokens : nil
        let today = Day(
            name: "Today", words: "\(shortCount(used))\(most.map { " of \(shortCount($0))" } ?? "") tokens",
            spoken: "\(countAloud(used))\(most.map { " of \(countAloud($0))" } ?? "") tokens", tokens: used)
        days = (isOfToday ? [today] : []) + past
        for index in days.indices {
            days[index].spoken = "\(days[index].name), \(days[index].spoken)"
        }
        facts =
            isOfToday
            ? [Fact("needed you", Self.needed(usage)), Fact("went wrong", Self.wrong(usage))] : []
    }

    private static func needed(_ usage: UsageSummary) -> String {
        let answered = usage.answeredInMs.map { ", answered in \(lasted(ms: $0))" } ?? ""
        return switch usage.asks {
        case ..<1: "not today"
        case 1: "once today\(answered)"
        default: "\(usage.asks) times today" + (answered.isEmpty ? "" : "\(answered) on average")
        }
    }

    private static func wrong(_ usage: UsageSummary) -> String {
        switch usage.failed {
        case ..<1: "no run failed today"
        case 1: "1 run failed today"
        default: "\(usage.failed) runs failed today"
        }
    }
}
