import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// What goes on in the factory, from its menu (docs/spec-ios.md §5.9).
struct ActivityScreen: View {
    let session: Session
    let store: FactoryStore
    let tab: Tabs

    @Environment(\.isDesk) private var isDesk

    /// Whether each of what the groups are made of is there, or won't come:
    /// a group that came later would push the others down.
    private var isRead: Bool {
        store.runs.isSettled && store.routines.isSettled && store.usage.isSettled
            && store.bots.isSettled && store.projects.isSettled
    }

    private var problems: [String?] {
        [
            store.runs.problem, store.routines.problem, store.usage.problem, store.bots.problem,
            store.projects.problem,
        ]
    }

    var body: some View {
        Page(
            session, store, tab, needs: Need.ofActivity.union([.bots, .projects]),
            writer: Writer(store, .page(from: "from factory")),
            problems: problems, isRead: isRead
        ) { _ in
        } content: { seen in
            if isDesk {
                DeskActivity(store: store, seen: seen)
            } else {
                groups(seen)
            }
        }
    }

    @ViewBuilder
    private func groups(_ seen: Seen) -> some View {
        let groups = store.overview(at: seen.moment).groups
        if groups.isEmpty, store.runs.value != nil {
            if session.canSend, let lead = store.leader.called {
                EmptyLine("Nothing is going on. Tell \(lead) what you want built.")
            } else {
                EmptyLine("Nothing is going on.")
            }
        }
        ForEach(groups, id: \.kind) { group in
            SectionLabel(name: group.kind.rawValue, isFirst: group.kind == groups[0].kind)
            VStack(alignment: .leading, spacing: 0) {
                ForEach(Array(group.lines.enumerated()), id: \.offset) { _, line in
                    item(seen.told(line))
                }
                if group.more > 0 {
                    more(group)
                }
            }
            .deskPanel()
        }
        // It has no label: these list what the groups are made of.
        if let routines = store.routines.value {
            VStack(alignment: .leading, spacing: 0) {
                link("Routines", count: "\(routines.routines.count)", .routines)
                link("Runs", count: nil, .runs)
            }
            .deskPanel()
            .padding(.top, Space.xxxl)
        }
    }

    private func item(_ told: Seen.Told) -> some View {
        let spoken = [told.name, told.second?.spoken].compactMap(\.self)
        return Opening(place: told.opens, spoken: spoken.joined(separator: ", ")) {
            Row {
                LeadView(lead: told.lead, beside: told.second)
            } main: {
                RowText(
                    title: .numbered(told.number, told.title), second: told.second,
                    titleLines: told.isWhole ? nil : 2)
            } tail: {
            }
        }
    }

    /// What a group leaves out is on the page that lists it all.
    private func more(_ group: Overview.Group) -> some View {
        let isRoutines = group.kind == .next
        let words = "\(group.more) more"
        return Opening(
            place: isRoutines ? .routines : .runs,
            spoken: "\(words), opens \(isRoutines ? "Routines" : "Runs")"
        ) {
            ShowMore(words: words)
        }
    }

    private func link(_ name: String, count: String?, _ place: Place) -> some View {
        let spoken = [name, count].compactMap(\.self).joined(separator: ", ")
        return Opening(place: place, spoken: spoken) {
            Row(hasLead: false) {
            } main: {
                RowText(title: Text(verbatim: name))
            } tail: {
                if let count {
                    Text(verbatim: count)
                        .type(.subheadline)
                        .foregroundStyle(Paint.muted)
                }
                Opens()
            }
        }
    }
}

extension Need {
    /// What Activity is made of. A tab's first screen reads it too: the
    /// factory's menu says how much of it needs a look.
    static let ofActivity: Set<Need> = [.runs, .routines, .usage]
}

extension FactoryStore {
    func overview(at moment: Moment) -> Overview {
        Overview(
            runs: runs.value ?? [], routines: routines.value, usage: usage.value, at: moment)
    }
}
