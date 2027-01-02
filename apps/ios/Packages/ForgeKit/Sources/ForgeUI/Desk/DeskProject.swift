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

    var body: some View {
        Group {
            if showsFiles {
                DeskFiles(session: session, store: store, project: name) { showsFiles = false }
                    .safeAreaInset(edge: .bottom, spacing: 0) {
                        if whereabouts.afterSending(in: store) != nil { DeskReceipt(store: store) }
                    }
            } else {
                project.onDesk(inALine(name), saysName: false)
            }
        }
    }

    private var project: some View {
        let read = store[board: name]
        return Page(
            session, store, .chats, needs: Set([Need.bots, .projects, .runs, .asks, .board(project: name)])
                .union(store.isHere ? [.files(project: name), .documents, .projectResults(name, before: nil)] : []),
            writer: Writer(store, .about(.project(name))),
            problems: [read.problem, store.projects.problem, store.bots.problem, store.asks.problem, store.runs.problem,
                       store.isHere ? store.shelf[results: name, before: nil].problem : nil],
            isRead: read.value != nil, hasPrompt: store.project(name) != nil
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
                let results = store.shelf[results: name, before: nil].value
                let done = results?.results ?? []
                if !now.isEmpty {
                    DeskProjectPart(name: "Now", isFirst: true)
                    ForEach(now, id: \.number) { card in work(card, isNext: false) }
                }
                if !done.isEmpty {
                    DeskProjectPart(
                        name: "Done", count: results?.total,
                        isFirst: now.isEmpty) {
                        whereabouts.push(.projectResults(name))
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
                let files = ProjectFiles(
                    project: name, files: store.shelf[files: name].value ?? [],
                    documents: store.shelf.documents.value ?? []).entries
                let noWork = now.isEmpty && done.isEmpty && next.isEmpty
                if store.isHere, !files.isEmpty {
                    DeskProjectPart(name: "Files", count: files.count, isFirst: noWork) { showsFiles = true }
                } else if noWork, read.problem == nil, store.project(name) != nil, store.projects.problem == nil,
                          canShowEmptyProject {
                    if board.cards.isEmpty {
                        if Hint(store.leader, bots: store.bots.value) != nil {
                            EmptyGuidance.project
                        } else {
                            EmptyGuidance(title: "No cards yet", next: "Add a pixelbot from the Bots section to start work.")
                        }
                    } else {
                        EmptyLine("Nothing is in progress or planned. Finished work appears here when it has a result.")
                    }
                }
                if let problem = store.shelf.documents.problem, store.isHere {
                    FailureLine(words: flowing(problem)) { store.retry([.documents]) }
                }
                if let problem = store.shelf[files: name].problem, store.isHere {
                    FailureLine(words: flowing(problem)) { store.retry([.files(project: name)]) }
                }
            }
        }
    }

    /// A missing or failed first page must never look like an empty project.
    private var canShowEmptyProject: Bool {
        guard session.reach == nil, store.isConnected, store.bots.value != nil,
              store.bots.problem == nil, store.asks.problem == nil, store.runs.problem == nil else { return false }
        guard store.isHere else { return true }
        let files = store.shelf[files: name]
        let documents = store.shelf.documents
        let results = store.shelf[results: name, before: nil]
        return files.value != nil && files.problem == nil
            && documents.value != nil && documents.problem == nil
            && results.value?.total == 0 && results.value?.next == nil && results.problem == nil
    }

    private func work(_ card: CardInfo, isNext: Bool) -> some View {
        let words = DeskWorkWords(card: card, isNext: isNext)
        return DeskWorkRow(
            store: store, title: card.title, bot: words.bot, under: words.under, card: card.number,
            mark: words.mark, works: card.state == .working
        ) { whereabouts.push(.card(card.number)) }
    }
}
#endif
