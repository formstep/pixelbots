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
    let looks: Looks

    init(_ store: FactoryStore, at moment: Moment, isAway: Bool) {
        self.store = store
        self.moment = moment
        self.isAway = isAway
        looks = store.looks
    }

    /// How long something goes on. None while the Mac is away.
    func lasted(since ms: Int) -> String? {
        isAway ? nil : ForgeText.lasted(ms: moment.ms - ms)
    }

    private static let asks = SecondLine.Part.status(.asksYou)

    /// A bot's face, or a ring for one the factory no longer has.
    private func face(_ bot: String) -> Lead {
        Lead(looks[bot])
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

    /// What stands under a chat: that something which arose there, and on no
    /// card, asks you; else how the newest message begins. None before
    /// anything was said.
    func second(ofChat channel: String) -> SecondLine? {
        if store.asks(in: channel) { return SecondLine(Self.asks) }
        return newest(of: store[newest: channel].value ?? []).map { SecondLine(.words($0)) }
    }

    // MARK: Its cards

    /// Who a card is for, how it stands, and what holds it.
    func second(of card: CardInfo) -> SecondLine {
        var line = SecondLine(
            .words(assignee(card.assignee)), card.state.map(SecondLine.Part.status))
        line.parts += card.notes.map(SecondLine.Part.words)
        return line
    }

    func assignee(_ actor: Actor?) -> String {
        switch actor {
        case nil: "no bot yet"
        case .bot(let bot): inALine(bot)
        case .you: "you"
        case .forge: "Forge"
        case .other(let word): inALine(word)
        }
    }

    /// The title of another card of the project, or its number.
    func title(ofCard number: Int, in project: String?) -> String {
        let cards = project.flatMap { store[board: $0].value?.cards } ?? []
        return cards.first { $0.number == number }.map { inALine($0.title) } ?? "#\(number)"
    }

    /// Its bot's face, or a dashed ring for a card that's no bot's.
    func lead(of card: CardInfo) -> Lead {
        guard case .bot(let bot) = card.assignee else { return .symbol(.noBot, .muted) }
        return face(bot)
    }

    // MARK: Activity

    /// A line of Activity, or a card on its bot's page.
    struct Told {
        var lead: Lead
        /// The card's number, before the title.
        var number: Int?
        var title: String
        var second: SecondLine?
        /// How its bot's last words begin, under that.
        var words: String?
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
                lead: .symbol(.failed, .failed), title: run.failure,
                second: SecondLine(.words(words(of: run)), .words(moment.when(run.updatedAtMs))),
                opens: .run(run.number))
        case .tripped(let routine):
            Told(
                lead: .symbol(.failed, .failed),
                title: "\(inALine(routine.name)) is off after failing",
                opens: .routine(routine.name))
        case .going(let run):
            told(
                run,
                SecondLine(
                    .words(inALine(run.bot)), .status(run.state),
                    lasted(since: run.createdAtMs).map(SecondLine.Part.words)))
        case .due(let routine, let at):
            Told(
                lead: starter(of: routine), title: inALine(routine.name),
                second: SecondLine(.words(routine.starts), .words(moment.when(at))),
                opens: .routine(routine.name))
        case .ended(let run): ended(run)
        }
    }

    private func told(_ run: RunSummary, _ second: SecondLine) -> Told {
        var told = Told(
            lead: face(run.bot), title: words(of: run), second: second,
            opens: .run(run.number))
        if case .card(let number, let title) = Work(run, store.leader) {
            told.number = number
            told.title = title ?? ""
        }
        return told
    }

    /// What came of a run; one that ended otherwise than by finishing says
    /// so, as its first line can't. Without an outcome or a card the first
    /// line is its routine, which the second then leaves out.
    private func ended(_ run: RunSummary) -> Told {
        let isDone = run.status == .known(.completed)
        let outcome = run.outcome
        let routine = outcome == nil && run.card == nil ? nil : run.routine
        var told = told(
            run,
            SecondLine(
                .words(inALine(run.bot)), routine.map { .words(inALine($0)) },
                isDone ? nil : .status(run.state), .words(moment.when(run.updatedAtMs))))
        if let outcome {
            (told.number, told.title) = (nil, outcome)
        }
        return told
    }

    /// What a run is for, in one piece: `#62 Export button`.
    private func words(of run: RunSummary) -> String {
        switch Work(run, store.leader) {
        case .card(let number, let title): "#\(number)" + (title.map { " \($0)" } ?? "")
        case .words(let words): words
        }
    }

    private func starter(of routine: RoutineInfo) -> Lead {
        if case .bot(let bot) = routine.action { face(bot) } else { .none }
    }
}
