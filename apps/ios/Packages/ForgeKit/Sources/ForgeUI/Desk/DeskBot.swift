#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// A bot: what it works on, or what it remembers from one task to the next.
struct DeskBot: View {
    let session: Session
    let store: FactoryStore
    let bot: String

    enum Side: Hashable { case work, memory }

    @State var side = Side.work

    var body: some View {
        Group {
            switch side {
            case .work:
                BotScreen(session: session, store: store, bot: bot, tab: .bots)
                    .scrollIndicators(.never)
                    .frame(maxWidth: Desk.page)
                    .frame(maxWidth: .infinity)
            case .memory:
                DeskMemory(session: session, store: store, bot: bot)
            }
        }
        .underDeskHead(inALine(bot), saysName: side == .memory) {
            Picker("Show", selection: $side) {
                Text("Work").tag(Side.work)
                Text("Memory").tag(Side.memory)
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .fixedSize()
        }
    }
}

/// Its notes to itself, the last written first. It keeps them up by itself:
/// tell it in a chat what to remember or to forget.
private struct DeskMemory: View {
    let session: Session
    let store: FactoryStore
    let bot: String

    @State private var words = ""

    var body: some View {
        let read = store.shelf[memories: bot]
        let all = read.value?.memories ?? []
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                if let problem = read.problem { EmptyLine("\(problem)") }
                if read.value != nil, all.isEmpty {
                    EmptyLine("\(inALine(bot)) hasn't noted anything yet.")
                }
                if all.count > Desk.cards {
                    DeskSearch(prompt: "Find a note", words: $words).padding(.bottom, Space.l)
                }
                ForEach(found(all), id: \.id) { memory in
                    VStack(alignment: .leading, spacing: Space.xs) {
                        MarkdownView(text: memory.text, style: .desk).equatable()
                        Text(verbatim: under(memory))
                            .type(.footnote)
                            .foregroundStyle(Paint.muted)
                    }
                    .textSelection(.enabled)
                    .padding(.vertical, Space.m)
                    .accessibilityElement(children: .combine)
                }
            }
            .padding(.horizontal, Space.xl)
            .padding(.bottom, Space.xxxl)
            .frame(maxWidth: Desk.page, alignment: .leading)
            .frame(maxWidth: .infinity)
        }
        .scrollIndicators(.never)
        .modifier(KeptUp(store: store, needs: [.bots, .memories(of: bot)]))
    }

    private func found(_ all: [MemoryInfo]) -> [MemoryInfo] {
        guard !words.isEmpty else { return all }
        return all.filter { memory in
            ([memory.text] + memory.tags).contains { $0.localizedCaseInsensitiveContains(words) }
        }
    }

    /// `2 h · from you · after reading something from outside`
    private func under(_ memory: MemoryInfo) -> String {
        let moment = Moment(session.clock.now(), calendar: session.clock.calendar)
        var words = [moment.when(memory.updatedAtMs)]
        if memory.byYou { words.append("from you") }
        if memory.tainted { words.append("after reading something from outside") }
        return words.joined(separator: " · ")
    }
}
#endif
