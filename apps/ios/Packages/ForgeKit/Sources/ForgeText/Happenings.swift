import ForgeWire

/// What happened in a factory that matters to somebody who doesn't follow
/// its bots: what came of a card, what needs an answer, and what got stuck.
/// Runs, tries and routines are in `Overview`.
public struct Happenings: Hashable, Sendable {
    public enum Kind: Hashable, Sendable {
        case finished, needsYou, stuck
    }

    public struct Event: Hashable, Sendable {
        public var kind: Kind
        public var bot: String
        /// `Refund a part of an order`: the card's title, or what was asked.
        public var about: String
        /// What came of it, in its bot's words.
        public var outcome: String?
        public var clock: String
        public var card: Int?
        public var run: Int

        /// `finished`, `needs your answer`, `got stuck`
        public var does: String {
            switch kind {
            case .finished: "finished"
            case .needsYou: "needs your answer"
            case .stuck: "got stuck"
            }
        }

        /// `10:36, reviewer finished: Refund a part of an order. It reads well.`
        public var spoken: String {
            "\(clock), \(bot) \(does): \(about)" + (outcome.map { ". \($0)" } ?? "")
        }
    }

    public struct Day: Hashable, Sendable {
        /// `Today`, `Yesterday`, `Tuesday`, `12 December`
        public var name: String
        public var events: [Event]
    }

    /// The newest first, and so are a day's events.
    public var days: [Day]

    private static let shown = 14 * 24 * 3_600_000
    private static let most = 60

    public init(runs: [RunSummary], _ leader: Leader, at moment: Moment) {
        let newest = runs.sorted { ($0.updatedAtMs, $0.number) > ($1.updatedAtMs, $1.number) }
        // A card is told of once, by the last that happened to it: that a bot
        // tried again, or another looked at it before, is a detail.
        var told: Set<Int> = []
        var days: [Day] = []
        var count = 0
        for run in newest where moment.ms - run.updatedAtMs < Self.shown && count < Self.most {
            if let card = run.card {
                guard told.insert(card).inserted else { continue }
            }
            guard let kind = Self.kind(of: run) else { continue }
            let day = Self.name(of: run.updatedAtMs, at: moment)
            if days.last?.name != day { days.append(Day(name: day, events: [])) }
            days[days.count - 1].events.append(Event(run, kind, leader, at: moment))
            count += 1
        }
        self.days = days
    }

    /// None for what goes on, what you stopped, and what a bot did that no
    /// card asked for, such as an answer in a chat.
    private static func kind(of run: RunSummary) -> Kind? {
        if run.standing == .known(.asksYou) { return .needsYou }
        return switch run.status {
        case .known(.completed): run.card == nil ? nil : .finished
        case .known(.failed): .stuck
        default: nil
        }
    }

    private static func name(of atMs: Int, at moment: Moment) -> String {
        if moment.isSameDay(atMs, moment.ms) { return "Today" }
        if moment.isYesterday(atMs) { return "Yesterday" }
        return moment.ms - atMs < 6 * 24 * 3_600_000 ? moment.weekday(atMs) : moment.day(atMs)
    }
}

extension Happenings.Event {
    fileprivate init(
        _ run: RunSummary, _ kind: Happenings.Kind, _ leader: Leader, at moment: Moment
    ) {
        self.kind = kind
        bot = inALine(run.bot)
        about =
            switch Work(run, leader) {
            case .card(let number, let title): title ?? "#\(number)"
            case .words(let words): words
            }
        outcome = kind == .finished ? run.outcome : nil
        clock = moment.clock(run.updatedAtMs)
        (card, self.run) = (run.card, run.number)
    }
}
