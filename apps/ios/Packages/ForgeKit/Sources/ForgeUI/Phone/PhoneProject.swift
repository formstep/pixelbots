import ForgeStore
import ForgeText
import SwiftUI

/// The project's work in this tab. Files has no place on a phone.
struct PhoneProject: View {
    let session: Session
    let store: FactoryStore
    let name: String
    let tab: Tabs

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        let board = store[board: name]
        let project = store.project(name)
        let gone = store.projects.value != nil && project == nil
        Page(
            session, store, tab,
            needs: gone ? [.projects] : PhoneResultList.needs(name, in: store).union([.projects, .asks, .board(project: name)]),
            writer: gone ? nil : Writer(store, .about(.project(name))),
            problems: gone ? [store.projects.problem] : [board.problem, store.projects.problem, store.bots.problem, store.asks.problem, store.shelf[results: name, before: nil].problem],
            isRead: gone || board.value != nil, hasPrompt: !gone
        ) { seen in
            if let project { PhoneProjectHead(project: project, seen: seen) }
        } content: { seen in
            if gone {
                EmptyLine("\(inALine(name)) isn't there any more.")
            } else if let board = board.value {
                let work = PhoneProjectWork(board)
                if !work.now.isEmpty {
                    PhoneSection(name: "Now")
                    ForEach(work.now, id: \.number) { PhoneWorkRow(card: $0, seen: seen) }
                }
                PhoneProjectDone(store: store, project: name, seen: seen)
                if !work.next.isEmpty {
                    PhoneSection(name: "Next", all: work.next.count > 3 ? work.next.count : nil, open: { whereabouts.push(.next(name)) })
                    ForEach(work.next.prefix(3), id: \.number) { PhoneWorkRow(card: $0, seen: seen) }
                }
                if board.cards.isEmpty {
                    EmptyLine("No work here yet. Ask the lead in Chat.")
                }
            }
        }
        .environment(\.pageInset, Phone.pageInset)
    }
}
