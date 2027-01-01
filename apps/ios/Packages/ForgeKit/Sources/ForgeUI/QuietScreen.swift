import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The projects where nothing goes on, pushed from the chats: when each
/// was last used, and what it's about.
struct QuietScreen: View {
    let session: Session
    let store: FactoryStore
    let tab: Tabs

    var body: some View {
        Page(
            session, store, tab, needs: [.bots, .projects],
            problems: [store.projects.problem, store.bots.problem],
            isRead: store.projects.value != nil, hasPrompt: false
        ) { _ in
        } content: { seen in
            if store.projects.value != nil, store.quietProjects.isEmpty {
                // The last one woke while this was open.
                EmptyLine("No project is quiet now.")
            }
            ForEach(store.quietProjects, id: \.name) { project in
                let name = inALine(project.name)
                let time = seen.moment.brief(project.lastAtMs)
                let isNew = store.hasNews(in: project.name)
                ChatsRow(
                    place: .project(project.name), looks: project.bots.prefix(4).map { seen.looks[$0] },
                    symbol: .project, name: name, time: time, isNew: isNew,
                    spoken: [name, project.start, time, isNew ? "new messages" : nil]
                        .compactMap(\.self).joined(separator: ", ")
                ) {
                    if let start = project.start { Text(verbatim: held(start)) }
                }
            }
        }
    }
}
