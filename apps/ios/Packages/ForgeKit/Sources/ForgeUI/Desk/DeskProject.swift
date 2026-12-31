#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// A project's work, without a second chat or a board in columns.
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
                DeskFiles(session: session, store: store, project: name)
                    .underDeskHead(inALine(name)) {
                        HStack {
                            Button("Back to project", systemImage: "chevron.left") { showsFiles = false }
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
            session, store, .projects, needs: Set([Need.bots, .projects, .runs, .asks, .board(project: name)])
                .union(store.isHere ? [.files(project: name)] : []),
            problems: [read.problem, store.projects.problem], isRead: read.value != nil,
            hasPrompt: false
        ) { _ in
            DeskPageHead(title: inALine(name)) {
                if let project = store.projects.value?.first(where: { $0.name == name }), !project.about.isEmpty {
                    Text(verbatim: flowing(String(project.about.split(whereSeparator: \.isNewline).first ?? ""))).type(.body).foregroundStyle(Paint.muted)
                }
            }
            .padding(.top, Space.xxl)
        } content: { _ in
            if let board = read.value {
                let columns = BoardList(board).columns.filter { $0.actsAs != .known(.done) }
                let going = columns.filter { ![.known(.backlog), .known(.ready)].contains($0.actsAs) }.flatMap(\.cards)
                let now = going.filter(\.waitsForYou)
                    + going.filter { !$0.waitsForYou && $0.state == .working }
                    + going.filter { !$0.waitsForYou && $0.state != .working }
                let next = columns.filter { [.known(.backlog), .known(.ready)].contains($0.actsAs) }.flatMap(\.cards)
                if now.isEmpty && next.isEmpty { EmptyLine("Nothing is under way here yet.") }
                if !now.isEmpty {
                    DeskWorkLabel(name: "Now", isFirst: true)
                    ForEach(now, id: \.number) { card in work(card, isNext: false) }
                }
                if !next.isEmpty {
                    DeskWorkLabel(name: "Next")
                    ForEach(showsNext ? next : Array(next.prefix(Desk.few)), id: \.number) { card in
                        work(card, isNext: true)
                    }
                    if !showsNext, next.count > Desk.few {
                        Button { showsNext = true } label: {
                            ShowMore(words: "\(next.count - Desk.few) more", hasLead: true)
                        }
                        .buttonStyle(DeskRowStyle(hangs: true))
                    }
                }
                if store.isHere {
                    DeskWorkLabel(name: "Files")
                    Button { showsFiles = true } label: {
                        HStack(spacing: Space.s) {
                            if let count = store.shelf[files: name].value?.count {
                                Text(count == 1 ? "1 file" : "\(count) files")
                            } else {
                                Text("Open files")
                            }
                            Image(systemName: "chevron.right").imageScale(.small)
                        }
                        .type(.footnote).foregroundStyle(Paint.muted)
                    }
                    .buttonStyle(AnswerStyle(isQuiet: true))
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
