#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// Questions are rows under Now; the history contains only what came of work.
struct DeskTimeline: View {
    let store: FactoryStore
    let seen: Seen
    let bot: String?

    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.deskConversation) private var conversation

    var body: some View {
        let asks = store.waitingAsks.filter { bot == nil || $0.requestedBy == bot }
        let runs = (store.runs.value ?? []).filter { bot == nil || $0.bot == bot }
        let active = runs.filter { run in
            run.isActive && run.standing != .known(.asksYou) && !asks.contains { $0.run == run.number }
        }.sorted { $0.number < $1.number }
        let days = Happenings(runs: runs, store.leader, at: seen.moment).days
        if !asks.isEmpty || !active.isEmpty {
            DeskWorkLabel(name: "Now", isFirst: true)
            ForEach(asks, id: \.id) { ask in
                let place = store.place(of: ask)
                let page = AskPage(ask, place, store.leader, seen.moment)
                DeskWorkRow(
                    store: store, title: place.title ?? page.head, bot: page.bot,
                    under: "needs you", card: place.card, mark: .dot, hasFace: bot == nil
                ) { conversation.does(DeskConversation(question: ask.id)) }
            }
            ForEach(active, id: \.number) { run in
                DeskWorkRow(
                    store: store, title: run.cardTitle ?? run.outcome ?? (run.card == nil ? "Work in Chat" : "Card"), bot: run.bot,
                    under: run.card.flatMap { card in store.boards.value?.first { $0.numbers.contains(card) }?.project } ?? "Chat", card: run.card, hasFace: bot == nil, works: run.state == .working
                ) { open(run.card) }
            }
        }
        ForEach(days, id: \.name) { day in
            let events = day.events.filter { event in
                event.kind != .needsYou && !asks.contains { ask in
                    event.card != nil && store.card(of: ask) == event.card
                }
            }
            if !events.isEmpty {
                DeskWorkLabel(name: day.name)
                ForEach(events, id: \.run) { event in
                    DeskWorkRow(
                        store: store, title: event.about, bot: event.bot,
                        under: event.kind == .finished ? "finished" : "got stuck",
                        card: event.card, mark: event.kind == .stuck ? .crack : nil,
                        time: event.clock, hasFace: bot == nil
                    ) { open(event.card) }
                }
            }
        }
        if store.hasCurrentActivity, !seen.isAway, asks.isEmpty, active.isEmpty,
           days.allSatisfy({ $0.events.allSatisfy { $0.kind == .needsYou } }) {
            if let bot, let bots = store.bots.value, !bots.contains(where: { $0.id == bot }) {
                EmptyGuidance(title: "Pixelbot unavailable", next: "Choose another pixelbot in the sidebar.")
            } else {
                EmptyGuidance(
                    title: "No activity to show",
                    next: bot == nil ? "Describe a task in Chat to get started." : "Send a message below to start a task.")
            }
        }
    }

    private func open(_ card: Int?) {
        if let card { whereabouts.push(.card(card)) } else { conversation.does(DeskConversation()) }
    }
}
#endif
