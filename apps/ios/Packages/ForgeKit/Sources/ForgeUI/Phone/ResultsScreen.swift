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
        let gone = store.isGone(.project(project))
        let loaded = store.shelf[results: project, before: nil]
        Page(session, store, tab, needs: gone ? [.projects] : pages.needs(project).union([.projects]),
             writer: gone ? nil : Writer(store, .about(.project(project))),
             problems: gone ? [] : pages.problems(project, in: store), isRead: gone || loaded.value != nil,
             hasLead: false, hasPrompt: !gone
        ) { _ in
            if !gone {
                Text(verbatim: inALine(project)).type(.title2).foregroundStyle(Paint.text)
                    .accessibilityAddTraits(.isHeader)
                    .padding(.leading, Phone.pageInset - Phone.chatInset)
                    .padding(.bottom, Space.m)
            }
        } content: { seen in
            let results = pages.results(project, in: store)
            if gone { EmptyLine("\(inALine(project)) isn't there any more.") }
            if loaded.value != nil {
                if results.isEmpty, !gone, loaded.value?.total == 0, loaded.value?.next == nil,
                   loaded.problem == nil, session.reach == nil {
                    EmptyGuidance.results
                }
                ForEach(results, id: \.card) { result in
                    PhoneResultCard(store: store, result: result, seen: seen)
                        .padding(.bottom, Space.l)
                }
                if !gone, let next = pages.next(project, in: store) {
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
