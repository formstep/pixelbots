import ForgeStore
import ForgeText
import ForgeWire

// What a row says, worked out apart from how it's drawn, so a test reads it
// (docs/spec-ios.md §5.2, §5.7, §5.9).

/// What a row is worked out with: the store, the time, and whether the Mac
/// is away, when a time that counts up would count wrongly.
@MainActor
struct Seen {
    let store: FactoryStore
    let moment: Moment
    let isAway: Bool
    let sparks: Sparks

    init(_ store: FactoryStore, at moment: Moment, isAway: Bool) {
        self.store = store
        self.moment = moment
        self.isAway = isAway
        sparks = Sparks(bots: (store.bots.value ?? []).map(\.id))
    }

    /// How long something goes on. None while the Mac is away.
    func lasted(since ms: Int) -> String? {
        isAway ? nil : ForgeText.lasted(ms: moment.ms - ms)
    }

    // MARK: Bots

    /// What a bot does; its description when it's idle.
    func second(of bot: BotInfo) -> SecondLine {
        guard let standing = Standing.of(bot: bot.status) else {
            return SecondLine(.words(inALine(bot.description)))
        }
        return SecondLine(.status(standing), more(of: bot).map(SecondLine.Part.words))
    }

    private func more(of bot: BotInfo) -> String? {
        let run = store.run(of: bot)
        return switch bot.status {
        case .known(.running), .known(.queued): run.flatMap { lasted(since: $0.createdAtMs) }
        case .known(.waiting): store.ask(of: bot)?.ask.inAFewWords(card: run?.card)
        case .known(.idle), .known(.interrupted), .other: nil
        }
    }

    // MARK: The board

    /// Who a card is for, how its run stands, and what holds it.
    func second(of card: CardInfo) -> SecondLine {
        var line = SecondLine(assignee(card.assignee), card.standing.map(SecondLine.Part.status))
        line.parts += card.notes.map(SecondLine.Part.words)
        return line
    }

    private func assignee(_ actor: Actor?) -> SecondLine.Part {
        switch actor {
        case nil: .words("no bot yet")
        case .bot(let bot): .bot(bot, sparks[bot])
        case .you: .words("you")
        case .forge: .words("Forge")
        case .other(let word): .words(inALine(word))
        }
    }

    // MARK: The factory's page

    /// A line of the factory's page.
    struct Told {
        enum Lead {
            case symbol(Symbol)
            case avatar(Avatar)
            /// A workflow's line: no bot of its own.
            case none
        }

        var lead: Lead
        /// The card's number, before the title.
        var number: Int?
        var title: String
        var second: SecondLine?
        var when: String?
        /// None opens nothing.
        var opens: Place?
        /// Whether it's a sentence of Forge's, shown whole.
        var isWhole = false
    }

    func told(_ line: Overview.Line) -> Told {
        switch line {
        case .spent:
            Told(
                lead: .symbol(.warns),
                title: "Today's tokens are used. Routines start nothing more today.",
                isWhole: true)
        case .failed(let run):
            Told(
                lead: .symbol(.failed), title: run.failure,
                second: SecondLine(.words(words(of: run))),
                when: moment.when(run.updatedAtMs), opens: .run(run.number))
        case .tripped(let routine):
            Told(
                lead: .symbol(.failed),
                title: "\(inALine(routine.name)) is off after failing",
                opens: .routine(routine.name))
        case .going(let run): going(run)
        case .due(let routine, let at):
            Told(
                lead: starter(of: routine), title: inALine(routine.name),
                second: SecondLine(.words(routine.starts)), when: moment.when(at),
                opens: .routine(routine.name))
        case .ended(let run): ended(run)
        }
    }

    private func going(_ run: RunSummary) -> Told {
        var told = Told(
            lead: avatar(run.bot, run.status), title: words(of: run),
            second: SecondLine(.words(inALine(run.bot)), .status(run.standing)),
            when: lasted(since: run.createdAtMs), opens: .run(run.number))
        if case .card(let number, let title) = work(of: run) {
            told.number = number
            told.title = title ?? ""
        }
        return told
    }

    /// What came of a run; one that ended otherwise than by finishing says
    /// so, as its first line can't.
    private func ended(_ run: RunSummary) -> Told {
        let isDone = run.status == .known(.completed)
        var told = going(run)
        if let outcome = run.outcome {
            (told.number, told.title) = (nil, outcome)
        }
        told.lead = avatar(run.bot, nil)
        told.second = SecondLine(
            .words(inALine(run.bot)), run.routine.map { .words(inALine($0)) },
            isDone ? nil : .status(run.standing))
        told.when = moment.when(run.updatedAtMs)
        return told
    }

    private func work(of run: RunSummary) -> Work {
        Work(run, title: store.title)
    }

    /// What a run is for, in one piece: `#62 Export button`.
    private func words(of run: RunSummary) -> String {
        switch work(of: run) {
        case .card(let number, let title): "#\(number)" + (title.map { " \($0)" } ?? "")
        case .words(let words): words
        }
    }

    private func starter(of routine: RoutineInfo) -> Told.Lead {
        if case .bot(let bot) = routine.action { avatar(bot, nil) } else { .none }
    }

    /// A bot's avatar with the shape of what a run of it does. Of a run
    /// that's over, or yet to come, the bot alone.
    private func avatar(_ bot: String, _ status: Word<RunStatus>?) -> Told.Lead {
        let shape: BotStatus =
            switch status {
            case .known(.running): .running
            case .known(.queued): .queued
            case .known(.interrupted): .interrupted
            default: .idle
            }
        return .avatar(Avatar(sparks[bot], .known(shape)))
    }
}

/// A screen a row opens.
enum Place: Hashable {
    case chat(String)
    case card(Int)
    case run(Int)
    case routine(String)
    case routines
    case runs
}
