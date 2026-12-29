import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// A bot: who it is, and the cards it works on by their projects
/// (docs/spec-ios.md §5.10). It's no chat: what's written here goes to the
/// factory's, addressed to it.
struct BotScreen: View {
    let session: Session
    let store: FactoryStore
    let bot: String
    let tab: Tabs

    /// The projects whose done cards all show, once "Show all 12" was tapped.
    @State private var whole: Set<String> = []

    var body: some View {
        let known = store.bots.value?.first { $0.id == bot }
        let isGone = store.bots.value != nil && known == nil
        let problems = [store.bots.problem, store.projects.problem, store.runs.problem]
            + store.busyProjects.map { store[board: $0.name].problem }
        let isRead = known == nil ? isGone : store.runs.isSettled && store.areBusyBoardsSettled
        Page(
            session, store, tab,
            needs: store.busyBoards.union([.bots, .projects, .runs, .asks]),
            writer: isGone ? nil : Writer(store, onBot: bot), problems: problems, isRead: isRead,
            hasLead: false
        ) { seen in
            if let known {
                BotHead(bot: known, look: seen.looks[bot], works: store.works(known))
            }
        } content: { seen in
            if isGone {
                EmptyLine("\(inALine(bot)) isn't there any more.")
            } else {
                cards(seen)
            }
        }
    }

    @ViewBuilder
    private func cards(_ seen: Seen) -> some View {
        let projects = store.work(of: bot)
        if projects.isEmpty { EmptyLine("What \(inALine(bot)) works on stands here.") }
        ForEach(projects) { project in
            let isWhole = whole.contains(project.id)
            SectionLabel(name: inALine(project.id))
            ForEach(isWhole ? project.cards : project.folded, id: \.number) { card in
                row(seen.told(ofBots: card))
            }
            if !isWhole, project.folded.count < project.cards.count {
                Button {
                    whole.insert(project.id)
                } label: {
                    ShowMore(words: "Show all \(project.done)", hasLead: false)
                }
                .buttonStyle(.plain)
            }
        }
    }

    private func row(_ told: Seen.Told) -> some View {
        let spoken = [told.name, told.second?.spoken, told.words].compactMap(\.self)
        return Opening(place: told.opens, spoken: spoken.joined(separator: ", ")) {
            Row(hasLead: false) {
            } main: {
                RowText(title: .numbered(told.number, told.title), second: told.second)
                if let words = told.words {
                    SecondLineView(line: SecondLine(.words(words)))
                        .lineLimit(2)
                }
            } tail: {
            }
        }
    }
}

/// Who a bot is, over what it works on. Its face looks while it works, and
/// while its rows load, from when the skeleton shows.
private struct BotHead: View {
    let bot: BotInfo
    let look: Look?
    let works: Bool

    @Environment(\.isPageLate) private var isPageLate

    var body: some View {
        HStack(spacing: Space.l) {
            FaceView(look: look, pixel: Pixel.page, isLooking: works || isPageLate)
            VStack(alignment: .leading, spacing: Space.xs) {
                Text(verbatim: inALine(bot.id))
                    .type(.title2)
                    .foregroundStyle(Paint.text)
                    .accessibilityAddTraits(.isHeader)
                Text(verbatim: flowing(bot.description))
                    .type(.subheadline)
                    .foregroundStyle(Paint.muted)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.top, Space.xs)
    }
}

/// What a bot works on in one project.
struct BotsWork: Hashable, Identifiable {
    /// The project's name.
    var id: String
    /// What goes on, then what waits, then what's done.
    var cards: [CardInfo]
    /// Those that show before "Show all 12" is tapped.
    var folded: [CardInfo]
    var done: Int
    /// Whether any of it goes on.
    var isGoing: Bool

    private static let mostDone = 5

    fileprivate init(_ project: String, _ all: [CardInfo]) {
        let done = all.filter(\.isDone)
            .sorted { ($0.updatedAtMs, $0.number) > ($1.updatedAtMs, $1.number) }
        let left = all.filter { !$0.isDone }.sorted { ($0.turn, $0.number) < ($1.turn, $1.number) }
        id = project
        cards = left + done
        folded = left + done.prefix(Self.mostDone)
        self.done = done.count
        isGoing = left.first?.turn == 0
    }
}

extension CardInfo {
    fileprivate var isDone: Bool { column == .known(.done) }

    /// Where it comes among a bot's cards that aren't done.
    fileprivate var turn: Int {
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

extension FactoryStore {
    /// What a bot works on, the projects where it's at work first.
    func work(of bot: String) -> [BotsWork] {
        let all = busyProjects.compactMap { project -> BotsWork? in
            let cards = cards(for: bot, in: project.name)
            return cards.isEmpty ? nil : BotsWork(project.name, cards)
        }
        return all.filter(\.isGoing) + all.filter { !$0.isGoing }
    }
}

extension Seen {
    /// A card on its bot's page: how it stands and since when, or what it
    /// waits for, and how its bot's last words begin while they say something
    /// the state doesn't.
    func told(ofBots card: CardInfo) -> Told {
        let run = card.run.flatMap { run in
            store.runs.value?.first { $0.number == run.number }
        }
        var line: SecondLine
        var words: String?
        if card.isDone {
            line = SecondLine(.status(.done), .words(moment.when(card.updatedAtMs)))
        } else if let state = card.state {
            // The time there is one of is the last run's: a card that comes
            // in or can't start is past that.
            let isRuns = ![.known(.comingIn), .known(.onNoBranch)].contains(card.standing)
            let since = (isRuns ? run : nil).flatMap { run in
                run.isActive ? lasted(since: run.createdAtMs) : moment.when(run.updatedAtMs)
            }
            line = SecondLine(.status(state), since.map(SecondLine.Part.words))
            if [.known(.working), .known(.failed)].contains(card.standing) {
                words = run?.said.map(flowing)
            }
        } else {
            line = SecondLine()
            if card.waitsFor?.isEmpty ?? true {
                line.parts = [.words(inALine(card.shownIn.name).lowercased())]
            }
        }
        if !card.isDone { line.parts += card.notes.map(SecondLine.Part.words) }
        return Told(
            lead: .none, number: card.number, title: inALine(card.title), second: line,
            words: words, opens: .card(card.number))
    }
}
