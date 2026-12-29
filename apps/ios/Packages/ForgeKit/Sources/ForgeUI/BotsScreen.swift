import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The factory's chat, and the whole team in the factory's own order
/// (docs/spec-ios.md §5.10).
struct BotsScreen: View {
    let session: Session
    let store: FactoryStore

    /// How much of the newest message shows at the accessibility sizes.
    private static let mostLinesOfChat = 3

    var body: some View {
        Page(
            session, store, .bots,
            needs: store.busyBoards.union(Need.ofActivity).union([
                .bots, .projects, .asks, .newest(in: Leader.everyones),
            ]),
            problems: [
                store.bots.problem, store.projects.problem, store.asks.problem,
                store.runs.problem, store[newest: Leader.everyones].problem,
            ],
            // What a bot works on would take the place of what it's for.
            isRead: store.bots.value != nil && store.runs.isSettled && store.asks.isSettled
                && store.areBusyBoardsSettled
        ) { _ in
            PageName(.bots)
        } content: { seen in
            NameRow(
                place: .factorysChat, lead: .symbol(.chat, .muted), name: "Chat",
                second: seen.second(ofChat: Leader.everyones)
                    ?? SecondLine(.words("Ask for a project, or anything else")),
                mostLargeLines: Self.mostLinesOfChat, isNew: store.hasNewsInFactorysChat)
            ForEach(store.team, id: \.id) { bot in
                NameRow(
                    place: .bot(bot.id), lead: Lead(seen.looks[bot.id]), name: inALine(bot.id),
                    second: seen.second(of: bot))
            }
        }
        .environment(\.leadSize, .bots)
    }
}

extension FactoryStore {
    /// The bots, the lead first and the rest in the factory's own order.
    var team: [BotInfo] {
        let bots = bots.value ?? []
        return bots.filter { $0.id == lead?.id } + bots.filter { $0.id != lead?.id }
    }

    var areBusyBoardsSettled: Bool {
        projects.isSettled && busyProjects.allSatisfy { self[board: $0.name].isSettled }
    }
}

extension Seen {
    /// One thing a bot works on, and how that stands.
    private struct Work {
        var what: SecondLine.What?
        var state: Standing
        /// Where it comes among the others.
        var turn: Int
        var atMs: Int

        /// None for what the row passes over.
        init?(_ what: SecondLine.What?, _ standing: Word<Stands>?, _ state: Standing?, atMs: Int) {
            guard let state, let turn = standing?.turn else { return nil }
            (self.what, self.state, self.turn, self.atMs) = (what, state, turn, atMs)
        }
    }

    /// What a bot's row says: of all it works on, the one that needs you
    /// first; without any, what it's for.
    func second(of bot: BotInfo) -> SecondLine {
        var works = store.cards(for: bot.id).compactMap { card in
            Work(
                .init(card: card.number, title: inALine(card.title)), card.standing, card.state,
                atMs: card.updatedAtMs)
        }
        // What it's at outside those cards, or before their board is read.
        let run = store.run(of: bot)
        if run?.card == nil || !works.contains(where: { $0.what?.card == run?.card }),
            let work = Work(run.map(place), bot.standing, bot.state, atMs: run?.updatedAtMs ?? 0)
        {
            works.append(work)
        }
        let first = works.min { ($0.turn, -$0.atMs) < ($1.turn, -$1.atMs) }
        guard let first else {
            return SecondLine(.words(brief(bot.description) ?? flowing(bot.description)))
        }
        return SecondLine(.status(first.state), what: first.what)
    }

    /// What a run is at: its card, its routine, or the chat it's in.
    private func place(_ run: RunSummary) -> SecondLine.What {
        if let card = run.card {
            return .init(card: card, title: run.cardTitle.map(inALine))
        }
        let isFactorys = store.leader.isChat(run.channel)
        return .init(
            title: run.routine.map(inALine)
                ?? (isFactorys ? "The factory's chat" : store.leader.chat(run.channel)))
    }
}

extension Word<Stands> {
    /// Where it comes among several things a bot works on: what needs you is
    /// first. None for what's over, and for a card nothing works on yet.
    fileprivate var turn: Int? {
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
