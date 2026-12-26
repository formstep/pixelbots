import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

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
        case .known(.waiting):
            store.ask(of: bot)?.ask.inAFewWords(card: run?.card, store.leader)
        case .known(.idle), .known(.interrupted), .other: nil
        }
    }

    private static let asks = SecondLine.Part.status(.asksYou)

    func lead(of bot: BotInfo) -> Lead {
        spark(bot.id, works: bot.status == .known(.running))
    }

    /// A bot's spark, which spins while the bot is known to work: with the
    /// Mac away nobody knows.
    private func spark(_ bot: String, works: Bool = false) -> Lead {
        .spark(Spark(look: sparks[bot], works: works && !isAway))
    }

    // MARK: Projects

    /// What waits there and how many cards are left; what it's about when
    /// there's neither. None when there's nothing to say.
    func second(of project: ProjectInfo) -> SecondLine? {
        let line = SecondLine(
            project.waits ? Self.asks : nil,
            (project.left ?? (project.waits ? nil : project.start)).map(SecondLine.Part.words))
        return line.parts.isEmpty ? nil : line
    }

    /// When it was last used, and what it's about.
    func second(ofQuiet project: ProjectInfo) -> SecondLine {
        SecondLine(
            .words(moment.day(project.lastAtMs)), project.start.map(SecondLine.Part.words))
    }

    /// What stands under a project's chat: that something which arose there,
    /// and on no card, asks you; else how the newest message begins. None
    /// before anything was said.
    func second(ofChat project: String) -> SecondLine? {
        if store.asks(in: project) { return SecondLine(Self.asks) }
        return newest(of: store[newest: project].value ?? [], store.leader)
            .map { SecondLine(.words($0)) }
    }

    // MARK: Its cards

    /// Who a card is for, how its run stands, and what holds it.
    func second(of card: CardInfo) -> SecondLine {
        var line = SecondLine(
            .words(assignee(card.assignee)), standing(of: card).map(SecondLine.Part.status))
        line.parts += card.notes.map(SecondLine.Part.words)
        return line
    }

    /// Only Forge's question says that its work didn't come in.
    private func standing(of card: CardInfo) -> Standing? {
        if case .done(let done)? = store.askIfDone(ofCard: card.number)?.ask, done.didntComeIn {
            return .didntComeIn
        }
        return card.standing
    }

    private func assignee(_ actor: Actor?) -> String {
        switch actor {
        case nil: "no bot yet"
        case .bot(let bot): store.leader.shown(bot)
        case .you: "you"
        case .forge: "Forge"
        case .other(let word): inALine(word)
        }
    }

    /// Its bot's spark, or a dashed ring for a card that's no bot's.
    func lead(of card: CardInfo) -> Lead {
        guard case .bot(let bot) = card.assignee else { return .symbol(.noBot, .muted) }
        return spark(bot, works: card.standing?.isWorking == true)
    }

    // MARK: A bot's page

    /// One of a bot's runs: what it was for or what came of it, and how it
    /// stands.
    func told(ofBot run: RunSummary) -> Told {
        let time = run.isActive ? lasted(since: run.createdAtMs) : moment.when(run.updatedAtMs)
        var told = told(
            run, works: false,
            SecondLine(.status(run.standing), time.map(SecondLine.Part.words)))
        told.lead = .none
        let error = run.status == .known(.failed) ? run.error.map(flowing) : nil
        if let outcome = error ?? run.outcome { (told.number, told.title) = (nil, outcome) }
        return told
    }

    // MARK: The factory's page

    /// A line of the factory's page.
    struct Told {
        var lead: Lead
        /// The card's number, before the title.
        var number: Int?
        var title: String
        var second: SecondLine?
        /// None opens nothing.
        var opens: Place?
        /// Whether it's a sentence of Forge's, shown whole.
        var isWhole = false

        /// The title as it's read aloud.
        var name: String {
            number.map { "#\($0) \(title)" } ?? title
        }
    }

    func told(_ line: Overview.Line) -> Told {
        switch line {
        case .spent:
            Told(
                lead: .symbol(.warns, .bad),
                title: "Today's tokens are used. Routines start nothing more today.",
                isWhole: true)
        case .failed(let run):
            Told(
                lead: .symbol(.failed, .failed), title: run.failure(store.leader),
                second: SecondLine(.words(words(of: run)), .words(moment.when(run.updatedAtMs))),
                opens: .run(run.number))
        case .tripped(let routine):
            Told(
                lead: .symbol(.failed, .failed),
                title: "\(inALine(routine.name)) is off after failing",
                opens: .routine(routine.name))
        case .going(let run):
            told(
                run, works: run.standing.isWorking,
                SecondLine(
                    .words(store.leader.shown(run.bot)), .status(run.standing),
                    lasted(since: run.createdAtMs).map(SecondLine.Part.words)))
        case .due(let routine, let at):
            Told(
                lead: starter(of: routine), title: inALine(routine.name),
                second: SecondLine(.words(routine.starts(store.leader)), .words(moment.when(at))),
                opens: .routine(routine.name))
        case .ended(let run): ended(run)
        }
    }

    private func told(_ run: RunSummary, works: Bool, _ second: SecondLine) -> Told {
        var told = Told(
            lead: spark(run.bot, works: works), title: words(of: run), second: second,
            opens: .run(run.number))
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
        var told = told(
            run, works: false,
            SecondLine(
                .words(store.leader.shown(run.bot)), run.routine.map { .words(inALine($0)) },
                isDone ? nil : .status(run.standing), .words(moment.when(run.updatedAtMs))))
        if let outcome = run.outcome {
            (told.number, told.title) = (nil, outcome)
        }
        return told
    }

    private func work(of run: RunSummary) -> Work {
        Work(run, store.leader, title: store.title)
    }

    /// What a run is for, in one piece: `#62 Export button`.
    private func words(of run: RunSummary) -> String {
        switch work(of: run) {
        case .card(let number, let title): "#\(number)" + (title.map { " \($0)" } ?? "")
        case .words(let words): words
        }
    }

    private func starter(of routine: RoutineInfo) -> Lead {
        if case .bot(let bot) = routine.action { spark(bot) } else { .none }
    }
}

/// What stands before a row's text.
enum Lead: Hashable {
    case spark(Spark)
    case project
    case symbol(Symbol, Paint)
    /// A line without a bot, as a workflow's. Its place stays empty.
    case none
}

struct LeadView: View {
    let lead: Lead

    var body: some View {
        switch lead {
        case .spark(let spark): SparkView(spark: spark)
        case .project: ProjectLead()
        case .symbol(let symbol, let paint): LeadSymbol(symbol: symbol, paint: paint)
        case .none: Color.clear
        }
    }
}

/// A screen a row opens.
enum Place: Hashable {
    /// A project's page, by its name.
    case project(String)
    /// And its chat.
    case chat(String)
    case quiet
    case card(Int)
    /// By its id.
    case bot(String)
    /// And its old chat.
    case old(String)
    /// One message whole, by its id, that's too long for its chat.
    case message(Talk, String)
    case run(Int)
    case routine(String)
    case routines
    case runs
}
