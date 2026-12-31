#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// Everything of one project: Now, Done, Next, Files.
struct DeskProject: View {
    let session: Session
    let store: FactoryStore
    let name: String

    @State private var showsNext = false
    @State private var showsFiles = false
    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.deskDestination) private var destination

    var body: some View {
        Group {
            if showsFiles {
                DeskFiles(session: session, store: store, project: name)
                    .underDeskHead("") {
                        HStack {
                            Button { showsFiles = false } label: {
                                Label { Text(verbatim: inALine(name)) } icon: { Symbol.back.drawn(Desk.icon) }
                            }
                            .buttonStyle(AnswerStyle(isQuiet: true))
                            Spacer()
                        }
                    }
            } else {
                project.onDesk(inALine(name), saysName: false) {
                    DeskTalk(label: "Talk about \(inALine(name))", words: "\(name) ")
                }
            }
        }
    }

    private var project: some View {
        let read = store[board: name]
        return Page(
            session, store, .chats, needs: Set([Need.bots, .projects, .runs, .asks, .board(project: name)])
                .union(store.isHere ? [.files(project: name), .results] : []),
            problems: [read.problem, store.projects.problem, store.isHere ? store.shelf.results.problem : nil],
            isRead: read.value != nil, hasPrompt: false
        ) { _ in
            DeskProjectHead(store: store, name: name)
        } content: { _ in
            if let board = read.value {
                let columns = BoardList(board).columns.filter { $0.actsAs != .known(.done) }
                let going = columns.filter { ![.known(.backlog), .known(.ready)].contains($0.actsAs) }.flatMap(\.cards)
                let now = going.filter(\.waitsForYou)
                    + going.filter { !$0.waitsForYou && $0.state == .working }
                    + going.filter { !$0.waitsForYou && $0.state != .working }
                let next = columns.filter { [.known(.backlog), .known(.ready)].contains($0.actsAs) }.flatMap(\.cards)
                let done = (store.shelf.results.value ?? []).filter { result in
                    result.project == name && board.cards.contains { $0.number == result.card && $0.isDone }
                }.sorted { ($0.atMs, $0.card) > ($1.atMs, $1.card) }
                if !now.isEmpty {
                    DeskProjectPart(name: "Now", isFirst: true)
                    ForEach(now, id: \.number) { card in work(card, isNext: false) }
                }
                if !done.isEmpty {
                    DeskProjectPart(name: "Done", count: done.count, isFirst: now.isEmpty) {
                        destination.does(.projectResults(name))
                    }
                    DeskProjectDone(store: store, results: done, moment: session.moment)
                }
                if !next.isEmpty {
                    DeskProjectPart(name: "Next", count: next.count, isFirst: now.isEmpty && done.isEmpty) {
                        showsNext.toggle()
                    }
                    ForEach(showsNext ? next : Array(next.prefix(Desk.few)), id: \.number) { card in
                        work(card, isNext: true)
                    }
                }
                if store.isHere, let files = store.shelf[files: name].value, !files.isEmpty {
                    DeskProjectPart(name: "Files", count: files.count) { showsFiles = true }
                }
                if let problem = store.shelf[files: name].problem, store.isHere {
                    FailureLine(words: flowing(problem)) { store.retry([.files(project: name)]) }
                }
            }
        }
    }

    private func work(_ card: CardInfo, isNext: Bool) -> some View {
        let words = DeskWorkWords(card: card, isNext: isNext)
        return DeskWorkRow(
            store: store, title: card.title, bot: words.bot, under: words.under,
            mark: words.mark, works: card.state == .working
        ) { whereabouts.push(.card(card.number)) }
    }
}
#endif
