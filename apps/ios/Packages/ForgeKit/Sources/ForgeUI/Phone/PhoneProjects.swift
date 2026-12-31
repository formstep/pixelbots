import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// Projects, not conversations. A row opens the project's work in this tab.
struct PhoneProjects: View {
    let session: Session
    let store: FactoryStore

    var body: some View {
        Page(
            session, store, .projects, needs: store.busyBoards.union([.projects, .bots, .asks]),
            problems: [store.projects.problem, store.bots.problem, store.asks.problem],
            isRead: store.projects.value != nil, hasLead: false, hasPrompt: false
        ) { _ in
        } content: { seen in
            if store.projects.value?.isEmpty == true { EmptyLine("No projects yet. Ask the lead for one in Chat.") }
            ForEach(store.busyProjects, id: \.name) { project in
                PhoneProjectRow(project: project, seen: seen)
            }
            let count = store.quietProjects.count
            if count > 0 {
                Opening(place: .quiet, spoken: "\(count) quiet projects") {
                    HStack(spacing: Space.xs) {
                        ShowMore(words: "\(count) quiet projects", hasLead: false)
                        Symbol.opens.drawn(Space.m).foregroundStyle(Paint.muted)
                    }
                }
            }
        }
        .environment(\.pageInset, Phone.pageInset)
    }
}
