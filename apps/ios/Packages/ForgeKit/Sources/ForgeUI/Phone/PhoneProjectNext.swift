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
        let gone = store.projects.value != nil && store.project(name) == nil
        Page(
            session, store, tab, needs: gone ? [.projects] : [.bots, .projects, .asks, .board(project: name)],
            problems: [board.problem, store.projects.problem], isRead: gone || board.value != nil, hasPrompt: false
        ) { _ in
            Text("Next").type(.title2).foregroundStyle(Paint.text).accessibilityAddTraits(.isHeader)
        } content: { seen in
            if gone {
                EmptyLine("\(inALine(name)) isn't there any more.")
            } else if let board = board.value {
                let next = PhoneProjectWork(board).next
                if next.isEmpty { EmptyLine("Nothing next here.") }
                ForEach(next, id: \.number) { PhoneWorkRow(card: $0, seen: seen) }
            }
        }
        .environment(\.pageInset, Phone.pageInset)
        .environment(\.phoneTalk, gone ? nil : .project(name))
    }
}
