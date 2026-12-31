import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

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
            guard let state, let turn = standing?.turnOnBotsRow else { return nil }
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
            return SecondLine(.words(briefOrWritten(bot.description)))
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
