import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The projects (docs/spec-ios.md §5.2).
struct ProjectsScreen: View {
    let session: Session
    let store: FactoryStore

    var body: some View {
        Page(
            session, store, .projects,
            needs: Need.ofActivity.union([.bots, .projects, .asks]),
            problems: [store.projects.problem, store.bots.problem, store.asks.problem],
            isRead: store.projects.value != nil && store.bots.isSettled
        ) { _ in
            PageName(.projects)
        } content: { seen in
            ForEach(store.busyProjects, id: \.name) { project in
                NameRow(
                    place: .project(project.name), lead: .project, name: inALine(project.name),
                    second: seen.second(of: project), isNew: store.hasNews(in: project.name))
            }
            let quiet = store.quietProjects.count
            if quiet > 0 {
                let what = quiet == 1 ? "project" : "projects"
                Opening(place: .quiet, spoken: "\(quiet) quiet \(what)") {
                    ShowMore(words: "\(quiet) quiet")
                }
            }
        }
    }
}

/// The projects where nothing goes on, pushed from the others: when each
/// was last used, and what it's about.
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
                NameRow(
                    place: .project(project.name), lead: .project, name: inALine(project.name),
                    second: seen.second(ofQuiet: project), isNew: store.hasNews(in: project.name))
            }
        }
    }
}

/// A row that begins with a name: a bot's, a project's, or a project's
/// chat.
struct NameRow: View {
    let place: Place
    let lead: Lead
    let name: String
    /// None is a row of one line.
    let second: SecondLine?
    /// The most lines the second takes at the accessibility sizes. None is
    /// all of them.
    var mostLargeLines: Int?
    /// Whether something in its chat is new.
    var isNew = false

    var body: some View {
        let spoken = [name, second?.spoken, isNew ? "new messages" : nil].compactMap(\.self)
        Opening(place: place, spoken: spoken.joined(separator: ", ")) {
            Row(tailIsAMark: true) {
                LeadView(lead: lead, beside: second)
            } main: {
                RowText(
                    title: Text(verbatim: name), second: second, titleLines: 1, secondLines: 1,
                    secondLargeLines: mostLargeLines)
            } tail: {
                if isNew { Unread() }
            }
        }
    }
}
