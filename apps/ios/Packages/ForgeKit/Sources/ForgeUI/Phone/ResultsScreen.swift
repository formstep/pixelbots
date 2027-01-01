import ForgeStore
import ForgeText
import SwiftUI

/// Results belong to one project, reached from its Done section, in the
/// same tab. There is no factory-wide Results page on the phone.
struct ResultsScreen: View {
    let session: Session
    let store: FactoryStore
    let project: String
    let tab: Tabs

    @State private var pages = ProjectResultPages()

    var body: some View {
        let loaded = store.shelf[results: project, before: nil]
        Page(session, store, tab, needs: pages.needs(project),
             writer: Writer(store, .about(.project(project))), problems: pages.problems(project, in: store), isRead: loaded.value != nil, hasLead: false
        ) { _ in
            Color.clear.frame(height: Space.s).accessibilityHidden(true)
        } content: { seen in
            let results = pages.results(project, in: store)
            if loaded.value != nil {
                if results.isEmpty { EmptyLine("When a bot finishes something you can see, it shows you here how it was and how it is.") }
                ForEach(results, id: \.card) { result in
                    PhoneResultCard(store: store, result: result, seen: seen)
                        .padding(.bottom, Space.l)
                }
                if let next = pages.next(project, in: store) {
                    Button("Show more") { pages.more(next) }
                        .buttonStyle(AnswerStyle(isQuiet: true))
                        .disabled(!store.isConnected)
                }
            }
        }
        .environment(\.pageInset, Phone.chatInset)
    }
}

extension FactoryStore {
    /// Both local and paired links have result.list; older Macs return a
    /// refusal, shown as a failed read rather than an empty project.
    var readsResults: Bool { true }
}
