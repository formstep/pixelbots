import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// One team and one timeline. Selecting the same face again shows everyone.
struct PhoneBots: View {
    let session: Session
    let store: FactoryStore

    @State private var selected: String?

    var body: some View {
        Page(
            session, store, .bots, needs: store.busyBoards.union([.bots, .projects, .boards, .runs, .asks]),
            problems: [store.bots.problem, store.runs.problem, store.asks.problem],
            isRead: store.bots.value != nil && store.runs.isSettled && store.asks.isSettled,
            hasPrompt: false
        ) { _ in
        } content: { seen in
            ScrollView(.horizontal) {
                HStack(alignment: .top, spacing: Space.s) {
                    ForEach(store.team.filter { $0.id != store.lead?.id }, id: \.id) { bot in
                        PhoneBotChoice(
                            bot: bot, seen: seen, selected: selected,
                            choose: { selected = selected == bot.id ? nil : bot.id })
                    }
                }
                .padding(.vertical, Space.m)
            }
            .scrollIndicators(.hidden)
            if let bot = store.bots.value?.first(where: { $0.id == selected }) {
                Text(verbatim: briefOrWritten(bot.description))
                    .type(.body).foregroundStyle(Paint.text)
                    .padding(.vertical, Space.s)
            }
            PhoneBotTimeline(store: store, seen: seen, selected: selected)
        }
        .environment(\.phoneTalk, selected.flatMap { id in
            store.bots.value?.contains { $0.id == id } == true ? .bot(id) : nil
        })
        .environment(\.pageInset, Phone.pageInset)
        .onChange(of: store.id) { selected = nil }
    }
}
