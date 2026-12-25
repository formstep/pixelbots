import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The lead's chat and, under it, the projects (docs/spec-ios.md §5.2).
struct ChatsScreen: View {
    let session: Session
    let store: FactoryStore

    static let needs: Set<Need> = [.bots, .projects, .runs, .asks]

    var body: some View {
        let problems = [
            store.projects.problem, store.bots.problem, store.runs.problem, store.asks.problem,
        ]
        Page(
            session, store, .chats, needs: Self.needs, problems: problems,
            isRead: store.projects.value != nil && store.bots.isSettled
        ) {
            PageName(tab: .chats)
        } content: { seen in
            if let lead = store.lead {
                NameRow(
                    place: .lead, lead: seen.lead(of: lead), name: inALine(lead.name),
                    second: seen.second(ofLead: lead), isNew: store.hasNewsInLeadsChat)
            }
            projects(seen, isFirst: store.lead == nil && problems.allSatisfy { $0 == nil })
        }
    }

    @ViewBuilder
    private func projects(_ seen: Seen, isFirst: Bool) -> some View {
        SectionLabel(name: "Projects", isFirst: isFirst)
        ForEach(store.busyProjects, id: \.name) { project in
            NameRow(
                place: .project(project.name), lead: .project, name: inALine(project.name),
                second: seen.second(of: project), isNew: store.hasNews(in: project.name))
        }
        let quiet = store.quietProjects.count
        if quiet > 0 {
            Opening(place: .quiet, spoken: "\(quiet) quiet \(quiet == 1 ? "project" : "projects")") {
                ShowMore(words: "\(quiet) quiet")
            }
        }
    }
}

/// The projects where nothing goes on, pushed from the first tab: when each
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
        ) {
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

/// A row that begins with a name: a bot's or a project's.
struct NameRow: View {
    let place: Place
    let lead: Lead
    let name: String
    /// None is a row of one line.
    let second: SecondLine?
    /// Whether something in its chat is new.
    var isNew = false

    var body: some View {
        let spoken = [name, second?.spoken, isNew ? "new messages" : nil].compactMap(\.self)
        Opening(place: place, spoken: spoken.joined(separator: ", ")) {
            Row {
                LeadView(lead: lead)
            } main: {
                RowText(
                    title: Text(verbatim: name), second: second, titleLines: 1, secondLines: 1)
            } tail: {
                if isNew { Unread() }
            }
        }
    }
}

/// Something new in a chat. It isn't amber: it doesn't wait for you.
private struct Unread: View {
    var body: some View {
        Circle()
            .fill(Paint.text)
            .frame(width: Fixed.unread, height: Fixed.unread)
    }
}
