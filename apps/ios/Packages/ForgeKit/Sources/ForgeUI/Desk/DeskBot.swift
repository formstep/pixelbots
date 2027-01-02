#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// One bot's work, or the whole team's timeline from the Bots heading.
struct DeskBot: View {
    let session: Session
    let store: FactoryStore
    var bot: String?

    var body: some View {
        let known = store.bots.value?.first { $0.id == bot }
        Page(
            session, store, .chats,
            needs: store.busyBoards.union([.bots, .projects, .runs, .asks, .boards]),
            writer: known.map { Writer(store, .bot($0.id)) },
            problems: [store.bots.problem, store.runs.problem, store.asks.problem, store.projects.problem],
            isRead: store.bots.isSettled && store.runs.isSettled,
            // Nobody reads what's written to a bot that isn't there.
            hasPrompt: bot == nil || known != nil
        ) { seen in
            if let known {
                BotHead(bot: known, look: seen.looks[known.id], works: store.works(known), hasMenu: store.isHere)
                    .padding(.top, Space.l)
            } else {
                DeskPageHead(title: "Bots") { EmptyView() }.padding(.top, Space.l)
            }
        } content: { seen in
            DeskTimeline(store: store, seen: seen, bot: bot)
        }
        .onDesk(bot.map(inALine) ?? "Bots", saysName: false)
    }
}

/// Its notes to itself, by the project they count in. It keeps them up by
/// itself: tell it in a chat what to remember or to forget.
struct DeskMemory: View {
    let session: Session
    let store: FactoryStore
    let bot: String

    @State private var words = ""
    @State private var showsGone = false

    var body: some View {
        let read = store.shelf[memories: bot]
        let known = store.bots.value?.first { $0.id == bot }
        Page(
            session, store, .chats, needs: [.bots, .memories(of: bot)], writer: Writer(store, .bot(bot)),
            problems: [read.problem, store.bots.problem], isRead: read.value != nil, hasLead: false, hasPrompt: false
        ) { seen in
            if let known {
                BotHead(bot: known, look: seen.looks[bot], works: store.works(known))
                    .padding(.top, Space.l)
            }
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
            if store.shelf[memories: bot].problem == nil, session.reach == nil {
                EmptyGuidance(title: "No saved notes", next: "In Chat, mention @\(inALine(bot)) and say what to remember.")
            }
        } else if groups.isEmpty {
            EmptyLine("No matching notes. Try another word or clear the search.")
        }
        ForEach(groups, id: \.whose) { group in
            SectionLabel(name: group.whose.heading, isFirst: group.whose == groups.first?.whose)
            ForEach(group.memories, id: \.id) { memory in
                Note(text: memory.text, under: under(memory), place: memory.place)
            }
        }
        if words.isEmpty, !list.gone.isEmpty { went(list.gone) }
    }

    /// Those that went in the last 30 days, folded: what the bot no longer
    /// goes by is only for whoever wonders where a note went.
    @ViewBuilder
    private func went(_ gone: [GoneMemory]) -> some View {
        if !showsGone {
            Button { showsGone = true } label: {
                HStack(spacing: Space.s) {
                    Symbol.opens.drawn(Desk.icon).foregroundStyle(Paint.muted).accessibilityHidden(true)
                    ShowMore(words: "Show \(gone.count) gone lately", hasLead: false)
                }
            }
            .buttonStyle(DeskRowStyle(hangs: true))
            .padding(.top, Space.m)
        } else {
            SectionLabel(name: "Gone lately")
            ForEach(gone, id: \.memory.id) { one in
                Note(text: one.memory.text, under: under(one.gone), place: one.gone.place, isGone: true)
            }
        }
    }

    private var moment: Moment { session.moment }

    /// `2 h · learned on #84: Excel split the amounts`
    private func under(_ memory: MemoryInfo) -> String {
        var words = [moment.when(memory.updatedAtMs)]
        if memory.byYou { words.append("from you") }
        if let learned = memory.learned(store.leader) { words.append(learned) }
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
    let place: String?
    var isGone = false

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xs) {
            if isGone {
                Text(verbatim: inALine(text)).type(.body).foregroundStyle(Paint.muted)
            } else {
                MarkdownView(text: text, style: .desk).equatable()
            }
            attribution.type(.footnote).foregroundStyle(Paint.muted)
        }
        .textSelection(.enabled)
        .padding(.vertical, Space.m)
    }

    @ViewBuilder private var attribution: some View {
        // Only the recorded source is a destination. A reason can contain
        // arbitrary numbers, including other cards.
        if let place, place.first == "#", let number = Int(place.dropFirst()),
           number > 0, place == "#\(number)", let range = under.range(of: place) {
            let before = Text(verbatim: String(under[..<range.lowerBound]))
            let after = Text(verbatim: String(under[range.upperBound...]))
            Opening(place: .originalCard(number), spoken: under) {
                Text("\(before)\(Text.cardNumber(number).foregroundStyle(Paint.text))\(after)")
                    .multilineTextAlignment(.leading)
                    .contentShape(.rect)
            }
            .textSelection(.disabled)
            .accessibilityHint("Opens the original card")
        } else {
            Text(verbatim: under)
        }
    }
}
#endif
