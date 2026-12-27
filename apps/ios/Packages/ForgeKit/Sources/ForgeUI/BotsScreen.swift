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
        var standing: Standing
        var atMs: Int
    }

    /// What a bot's row says: of all it works on, the one that needs you
    /// first; without any, what it's for.
    func second(of bot: BotInfo) -> SecondLine {
        var works = store.cards(for: bot.id).compactMap { card in
            standing(of: card).map {
                Work(what: .init(card: card.number, title: inALine(card.title)), standing: $0,
                     atMs: card.updatedAtMs)
            }
        }
        // What it's at outside those cards, or before their board is read.
        if let status = Standing.of(bot: bot.status) {
            let run = store.run(of: bot)
            if run?.card == nil || !works.contains(where: { $0.what?.card == run?.card }) {
                works.append(
                    Work(what: run.map(place), standing: run?.standing ?? status,
                         atMs: run?.updatedAtMs ?? 0))
            }
        }
        let first = works
            .compactMap { work in work.standing.comes.map { (work, $0) } }
            .min { ($0.1, -$0.0.atMs) < ($1.1, -$1.0.atMs) }?.0
        guard let first else { return SecondLine(.words(inALine(bot.description))) }
        return SecondLine(.status(first.standing), what: first.what)
    }

    /// What a run is at: its card, its routine, or the chat it's in.
    private func place(_ run: RunSummary) -> SecondLine.What {
        if let card = run.card {
            return .init(card: card, title: store.title(ofCard: card).map(inALine))
        }
        let isFactorys = store.leader.isChat(run.channel)
        return .init(
            title: run.routine.map(inALine)
                ?? (isFactorys ? "The factory's chat" : store.leader.chat(run.channel)))
    }
}

extension Standing {
    /// Where it comes among several things a bot works on: what needs you is
    /// first. None for what's over.
    fileprivate var comes: Int? {
        switch self {
        case .asksYou: 0
        case .finished, .didntComeIn: 1
        case .failed: 2
        case .working: 3
        case .queued: 4
        case .waitsForClaude: 5
        default: isOver ? nil : 6
        }
    }
}
