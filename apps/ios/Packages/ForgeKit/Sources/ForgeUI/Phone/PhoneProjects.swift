import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// Projects, not conversations. A row opens the project's work in this tab.
/// Held, it has a menu and can be dragged to another place.
struct PhoneProjects: View {
    let session: Session
    let store: FactoryStore

    @State private var order = ProjectOrder()
    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.accessibilityReduceMotion) private var isStill

    var body: some View {
        Page(
            session, store, .projects, needs: store.busyBoards.union([.projects, .bots, .asks]),
            problems: [store.projects.problem, store.bots.problem, store.asks.problem],
            isRead: store.projects.value != nil, hasLead: false
        ) { _ in
        } content: { seen in
            let (pinned, others) = (projects(.pinned), projects(.others))
            if store.projects.value?.isEmpty == true, store.projects.problem == nil, session.reach == nil {
                EmptyGuidance(title: "No projects yet", next: "Tap New project to describe your idea to the lead.")
            }
            VStack(alignment: .leading, spacing: 0) {
                if !pinned.isEmpty {
                    SectionLabel(name: "Pinned", isFirst: true)
                    rows(pinned, .pinned, seen)
                }
                if !others.isEmpty {
                    if !pinned.isEmpty { SectionLabel(name: "Others") }
                    rows(others, .others, seen)
                }
            }
            .reorderContainer(for: ProjectInfo.self, itemID: \.name, in: ProjectOrder.Part.self) { change in
                let part = change.destination.collectionID
                let next: String? = if case .before(let name) = change.destination.position { name } else { nil }
                order.move(
                    change.sources, to: part, before: next, shown: projects(part).map(\.name), in: store.id)
            }
            let count = store.quietProjects.count { !order.isPinned($0.name, in: store.id) }
            if count > 0 {
                let name = count == 1 ? "1 quiet project" : "\(count) quiet projects"
                Opening(place: .quiet, spoken: name) {
                    PhoneProjectLine(symbol: .folder, paint: .muted, name: name, isQuiet: true) {
                        Symbol.opens.drawn(Space.m).foregroundStyle(Paint.muted)
                    }
                }
            }
            if store.projects.value != nil {
                Button { whereabouts.write("New project:", in: store) } label: {
                    PhoneProjectLine(symbol: .add, paint: .muted, name: "New project", isQuiet: true) { EmptyView() }
                }
                .buttonStyle(.plain)
                .accessibilityHint("Begins a message to the lead")
            }
        }
        .environment(\.pageInset, Phone.pageInset)
        .onChange(of: store.id, initial: true) { order.open(store.id) }
    }

    private func projects(_ part: ProjectOrder.Part) -> [ProjectInfo] {
        order.sorted(part, all: store.projects.value ?? [], busy: store.busyProjects, in: store.id)
    }

    private func rows(_ projects: [ProjectInfo], _ part: ProjectOrder.Part, _ seen: Seen) -> some View {
        ForEach(projects, id: \.name) { project in
            PhoneProjectRow(project: project, seen: seen)
                // Held, it lifts off with a little room round it.
                .padding(.horizontal, Space.m)
                .background(Paint.canvas)
                .lifts(as: .rect(cornerRadius: Corner.bubble))
                .contextMenu { menu(project.name, in: projects.map(\.name), part) }
                .padding(.horizontal, -Space.m)
        }
        .reorderable(collectionID: part)
    }

    @ViewBuilder
    private func menu(_ name: String, in names: [String], _ part: ProjectOrder.Part) -> some View {
        let isPinned = part == .pinned
        let at = names.firstIndex(of: name) ?? 0
        Section {
            Button(isPinned ? "Unpin" : "Pin", systemImage: isPinned ? "pin.slash" : "pin") {
                moving { order.pin(name, !isPinned, in: store.id) }
            }
        }
        Section {
            Button("Move up", systemImage: "arrow.up") {
                moving { order.move([name], to: part, before: names[at - 1], shown: names, in: store.id) }
            }
            .disabled(at == 0)
            Button("Move down", systemImage: "arrow.down") {
                let next = at + 2 < names.count ? names[at + 2] : nil
                moving { order.move([name], to: part, before: next, shown: names, in: store.id) }
            }
            .disabled(at == names.count - 1)
        }
    }

    private func moving(_ change: () -> Void) {
        withAnimation(isStill ? nil : .default, change)
    }
}
