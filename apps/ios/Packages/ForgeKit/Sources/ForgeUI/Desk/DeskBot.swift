#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// A bot: what it works on, what it remembers from one task to the next, or
/// what it's told and may do.
struct DeskBot: View {
    let session: Session
    let store: FactoryStore
    let bot: String

    enum Side: Hashable { case work, memory, about }

    @State var side = Side.work

    var body: some View {
        Group {
            switch side {
            case .work: BotScreen(session: session, store: store, bot: bot, tab: .bots)
            case .memory: DeskMemory(session: session, store: store, bot: bot)
            case .about: DeskBotAbout(session: session, store: store, bot: bot)
            }
        }
        .onDesk(inALine(bot), saysName: false) {
            if store.isHere {
                Picker("Show", selection: $side) {
                    Text("Work").tag(Side.work)
                    Text("Memory").tag(Side.memory)
                    Text("About").tag(Side.about)
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .fixedSize()
            }
        }
    }
}

/// Who a bot is, over what it works on and what it remembers.
struct DeskBotHead: View {
    let bot: BotInfo
    let look: Look?
    let works: Bool

    var body: some View {
        DeskPageHead(title: inALine(bot.id), look: look, isLooking: works, hasFace: true) {
            Text(verbatim: inALine(bot.description))
                .type(.body)
                .foregroundStyle(Paint.muted)
                .textSelection(.enabled)
        }
    }
}

/// Its notes to itself, by the project they count in. It keeps them up by
/// itself: tell it in a chat what to remember or to forget.
private struct DeskMemory: View {
    let session: Session
    let store: FactoryStore
    let bot: String

    @State private var words = ""
    @State private var showsGone = false

    var body: some View {
        let read = store.shelf[memories: bot]
        let known = store.bots.value?.first { $0.id == bot }
        Page(
            session, store, .bots, needs: [.bots, .memories(of: bot)], writer: Writer(store, .bot(bot)),
            problems: [read.problem, store.bots.problem], isRead: read.value != nil, hasLead: false
        ) { seen in
            if let known { DeskBotHead(bot: known, look: seen.looks[bot], works: store.works(known)) }
        } content: { _ in
            if let list = read.value { notes(list) }
        }
    }

    @ViewBuilder
    private func notes(_ list: MemoryList) -> some View {
        let groups = list.groups(with: words)
        if list.memories.count > Desk.cards {
            DeskSearch(prompt: "Find a note", words: $words).padding(.bottom, Space.xl)
        }
        if list.memories.isEmpty {
            EmptyLine("\(inALine(bot)) hasn't noted anything yet. Tell it below what to remember.")
        } else if groups.isEmpty {
            EmptyLine("No note says that.")
        }
        ForEach(groups, id: \.whose) { group in
            SectionLabel(name: group.whose.heading, isFirst: group.whose == groups.first?.whose)
            ForEach(group.memories, id: \.id) { memory in
                Note(text: memory.text, under: under(memory))
            }
        }
        if words.isEmpty, !list.gone.isEmpty { went(list.gone) }
    }

    /// Those that went in the last 30 days, folded: what the bot no longer
    /// goes by is only for whoever wonders where a note went.
    @ViewBuilder
    private func went(_ gone: [GoneMemory]) -> some View {
        if !showsGone {
            Button { showsGone = true } label: { ShowMore(words: "Show \(gone.count) gone lately", hasLead: false) }
                .buttonStyle(DeskRowStyle(hangs: true))
            .padding(.top, Space.m)
        } else {
            SectionLabel(name: "Gone lately")
            ForEach(gone, id: \.memory.id) { one in
                Note(text: one.memory.text, under: under(one.gone), isGone: true)
            }
        }
    }

    private var moment: Moment { session.moment }

    /// `2 h · learned on #84: Excel split the amounts`
    private func under(_ memory: MemoryInfo) -> String {
        var words = [moment.when(memory.updatedAtMs)]
        if memory.byYou { words.append("from you") }
        if let learned = memory.learned(store.leader) { words.append(learned) }
        if memory.tainted { words.append("after reading something from outside") }
        return words.joined(separator: " · ")
    }

    private func under(_ gone: GoneMemory.Gone) -> String {
        let said = "\(moment.when(gone.atMs)) · \(gone.said(store.leader))"
        return gone.now.map { "\(said)\nNow: \(inALine($0))" } ?? said
    }
}

private struct Note: View {
    let text: String
    let under: String
    var isGone = false

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xs) {
            if isGone {
                Text(verbatim: inALine(text)).type(.body).foregroundStyle(Paint.muted)
            } else {
                MarkdownView(text: text, style: .desk).equatable()
            }
            Text(verbatim: under)
                .type(.footnote)
                .foregroundStyle(Paint.muted)
        }
        .textSelection(.enabled)
        .padding(.vertical, Space.m)
        // Text that can be selected isn't combined: it would go unheard.
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: "\(inALine(text)) \(under)"))
    }
}
#endif
