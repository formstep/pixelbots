import ForgeStore
import ForgeText
import SwiftUI

struct PhoneProjectNext: View {
    let session: Session
    let store: FactoryStore
    let name: String
    let tab: Tabs

    var body: some View {
        let board = store[board: name]
        let gone = store.isGone(.project(name))
        Page(
            session, store, tab, needs: gone ? [.projects] : [.bots, .projects, .asks, .board(project: name)],
            writer: gone ? nil : Writer(store, .about(.project(name))), problems: [board.problem, store.projects.problem], isRead: gone || board.value != nil, hasPrompt: !gone
        ) { _ in
            Text(verbatim: inALine(name)).type(.title2).foregroundStyle(Paint.text).accessibilityAddTraits(.isHeader)
        } content: { seen in
            if gone {
                EmptyLine("\(inALine(name)) isn't there any more.")
            } else if let board = board.value {
                let next = PhoneProjectWork(board).next
                if next.isEmpty, store[board: name].problem == nil, store.projects.problem == nil, session.reach == nil {
                    EmptyLine("No upcoming cards. Ask the lead to plan the next task.")
                }
                ForEach(next, id: \.number) { PhoneWorkRow(card: $0, seen: seen) }
            }
        }
        .environment(\.pageInset, Phone.pageInset)
    }
}
