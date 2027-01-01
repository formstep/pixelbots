import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The quiet projects, pushed from Projects: when each was last used,
/// and what it's about.
struct QuietScreen: View {
    let session: Session
    let store: FactoryStore
    let tab: Tabs

    var body: some View {
        Page(
            session, store, tab, needs: [.bots, .projects],
            problems: [store.projects.problem, store.bots.problem],
            isRead: store.projects.value != nil
        ) { _ in
        } content: { seen in
            if store.projects.value != nil, store.quietProjects.isEmpty {
                // The last one woke while this was open.
                EmptyLine("No project is quiet now.")
            }
            ForEach(store.quietProjects, id: \.name) { project in
                PhoneQuietProjectRow(project: project, seen: seen)
            }
        }
        .environment(\.pageInset, Phone.pageInset)
    }
}
