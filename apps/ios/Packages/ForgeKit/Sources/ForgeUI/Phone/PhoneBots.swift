import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// One team and one timeline. Selecting the same face again shows everyone.
struct PhoneBots: View {
    let session: Session
    let store: FactoryStore
    let tab: Tabs

    @State private var selected: String?

    init(session: Session, store: FactoryStore, tab: Tabs = .bots, bot: String? = nil) {
        self.session = session
        self.store = store
        self.tab = tab
        _selected = State(initialValue: bot)
    }

    /// The bot that's chosen, while the factory has it.
    private var known: String? {
        selected.flatMap { id in store.bots.value?.contains { $0.id == id } == true ? id : nil }
    }

    var body: some View {
        Page(
            session, store, tab, needs: store.busyBoards.union([.bots, .projects, .boards, .runs, .asks]),
            writer: known.map { Writer(store, .bot($0)) },
            problems: [store.bots.problem, store.runs.problem, store.asks.problem],
            isRead: store.bots.value != nil && store.runs.isSettled && store.asks.isSettled,
            // Nobody reads what's written to a bot that isn't there.
            hasPrompt: selected == nil || known != nil
        ) { _ in
        } content: { seen in
            ScrollViewReader { strip in
                PhoneStrip {
                    HStack(alignment: .top, spacing: Space.s) {
                        ForEach(store.team, id: \.id) { bot in
                            PhoneBotChoice(
                                bot: bot, seen: seen, selected: selected,
                                choose: { selected = selected == bot.id ? nil : bot.id })
                                .id(bot.id)
                        }
                    }
                }
                .onChange(of: selected, initial: true) { _, bot in
                    if let bot { strip.scrollTo(bot, anchor: .center) }
                }
            }
            .frame(minHeight: Phone.botChoiceHeight)
            .padding(.top, Space.s)
            if let bot = store.bots.value?.first(where: { $0.id == selected }) {
                let purpose = briefOrWritten(bot.description)
                if !purpose.isEmpty {
                    Text(verbatim: purpose)
                        .type(.subheadline).foregroundStyle(Paint.muted)
                        .padding(.vertical, Space.s)
                }
            }
            if let selected, store.bots.value != nil, !store.team.contains(where: { $0.id == selected }) {
                EmptyLine("\(inALine(selected)) isn't there any more.")
            } else {
                PhoneBotTimeline(store: store, seen: seen, selected: selected)
            }
        }
        .environment(\.pageInset, Phone.pageInset)
        .onChange(of: store.id) { selected = nil }
    }
}
