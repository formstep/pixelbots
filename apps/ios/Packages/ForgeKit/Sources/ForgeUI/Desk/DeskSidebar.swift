#if os(macOS)
import AppKit
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// Chat stays in reach while projects and pixelbots scroll together.
struct DeskSidebar: View {
    let session: Session
    let deleting: Deleting
    let selection: DeskPlace?

    @State private var showsQuiet = false
    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.deskDestination) private var destination

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Spacer()
                SidebarButton()
            }
            .padding(.horizontal, Desk.rowSides)
            .deskHeaderRow()
            .contentShape(.rect)
            .gesture(WindowDragGesture())
            DeskFactory(session: session)
            if let store = session.shown {
                chat(store)
                TimelineView(.periodic(from: .now, by: KeptUp.tick)) { _ in
                    ScrollView {
                        VStack(alignment: .leading, spacing: Desk.divide) {
                            DeskSidebarHeading(words: "Projects", adding: "New project") {
                                begin(.newProject, in: store)
                            }
                            if store.projects.value?.isEmpty == true, store.projects.problem == nil, session.reach == nil {
                                EmptyLine("Use + to start a project.").padding(.horizontal, Desk.rowSides)
                            }
                            projects(store.busyProjects, in: store)
                            let quiet = store.quietProjects
                            if !quiet.isEmpty {
                                DeskQuiet(
                                    label: quiet.count == 1 ? "1 quiet project" : "\(quiet.count) quiet projects",
                                    isOpen: $showsQuiet)
                                if showsQuiet { projects(quiet, in: store) }
                            }
                            DeskSidebarHeading(
                                words: "Bots", adding: "New bot", open: { destination.does(.bots) },
                                isChosen: selection == .bots || selection == .activity
                            ) { begin(.newBot, in: store) }
                            if store.bots.value?.isEmpty == true, store.bots.problem == nil, session.reach == nil {
                                EmptyLine("Use + to add a pixelbot.").padding(.horizontal, Desk.rowSides)
                            }
                            DeskTeam(store: store, moment: session.moment, selected: selection?.bot, deleting: deleting)
                        }
                        .padding(.horizontal, Desk.rowSides)
                        .padding(.bottom, Space.l)
                    }
                    .scrollIndicators(.never)
                }
                .id(store.id)
                .onChange(of: selection?.project, initial: true) { _, name in
                    if store.quietProjects.contains(where: { $0.name == name }) { showsQuiet = true }
                }
            } else {
                Spacer()
            }
        }
        .background { DeskSide() }
        .toolbar(removing: .sidebarToggle)
        .ignoresSafeArea(.container, edges: .top)
        .modifier(DeskKeptUp(store: session.shown))
    }

    private func chat(_ store: FactoryStore) -> some View {
        let chosen = selection == .chat
        let count = store.waiting
        let lead = store.lead.map { inALine($0.id) }
        let label = ["Chat", lead, "\(count) waiting"].compactMap { $0 }.joined(separator: ", ")
        return Button { destination.does(.chat) } label: {
            DeskSidebarLine(name: "Chat") {
                (chosen ? Symbol.phoneChatChosen : .phoneChat).drawn(Space.xl).foregroundStyle(Paint.text)
            } end: {
                if count > 0 {
                    Text(count, format: .number).type(.caption).foregroundStyle(Paint.onAccent)
                        .padding(.horizontal, Fixed.countSides)
                        .frame(minWidth: Fixed.count, minHeight: Fixed.count)
                        .background(Paint.accentFill, in: .capsule)
                }
            }
        }
        .buttonStyle(DeskRowStyle(isChosen: chosen))
        .accessibilityLabel(Text(verbatim: label))
        .accessibilityAddTraits(chosen ? .isSelected : [])
        .keyboardShortcut("1")
        .padding(.horizontal, Desk.rowSides)
    }

    private func projects(_ projects: [ProjectInfo], in store: FactoryStore) -> some View {
        ForEach(projects, id: \.name) { info in
            let chosen = selection?.project == info.name
            let name = inALine(info.name)
            let time = session.moment.brief(info.lastAtMs)
            Button { destination.does(.project(info.name)) } label: {
                DeskSidebarLine(name: name) {
                    (chosen ? Symbol.projectsChosen : .projects).drawn(Space.xl)
                        .foregroundStyle(info.quiet ? Paint.muted : Paint(Hue.standing(for: info.name)))
                } end: {
                    if info.waits { Symbol.waits.drawn(Desk.icon).foregroundStyle(Paint.attention) }
                    Text(verbatim: time).type(.footnote).foregroundStyle(chosen ? Paint.text : .muted)
                }
            }
            .buttonStyle(DeskRowStyle(isChosen: chosen))
            .accessibilityLabel(Text(verbatim: name))
            .accessibilityValue(Text(verbatim: info.waits ? "needs you, \(time)" : time))
            .accessibilityAddTraits(chosen ? .isSelected : [])
            .help(Text(verbatim: name))
            .deletes(.project(info.name), by: deleting, in: store)
        }
    }

    private func begin(_ command: Command, in store: FactoryStore) {
        let words = "/\(command.rawValue) "
        destination.does(.chat)
        let chat = store.chat(.lead)
        if !chat.draft.hasPrefix(words) { chat.draft = words + chat.draft }
        whereabouts.writeHere(on: .lead)
    }
}

struct DeskSidebarLine<Icon: View, End: View>: View {
    let name: String
    @ViewBuilder let icon: Icon
    @ViewBuilder let end: End

    var body: some View {
        HStack(spacing: Space.s) {
            icon.frame(width: Desk.tile, height: Desk.tile)
            Text(verbatim: name).type(.body).foregroundStyle(Paint.text)
                .lineLimit(1).frame(maxWidth: .infinity, alignment: .leading)
            end.fixedSize()
        }
    }
}

struct DeskQuiet: View {
    let label: String
    @Binding var isOpen: Bool
    @Environment(\.accessibilityReduceMotion) private var isStill

    var body: some View {
        Button { withAnimation(isStill ? nil : Desk.quick) { isOpen.toggle() } } label: {
            DeskSidebarLine(name: label) {
                Symbol.opens.drawn(Desk.icon).rotationEffect(.degrees(isOpen ? 90 : 0))
                    .foregroundStyle(Paint.muted)
            } end: { EmptyView() }
        }
        .buttonStyle(DeskRowStyle())
        .accessibilityLabel(Text(verbatim: label))
        .accessibilityValue(Text(isOpen ? "open" : "closed"))
    }
}

struct DeskTile<Content: View>: View {
    @ViewBuilder let content: Content
    @Environment(\.isDeskChosen) private var isChosen

    var body: some View {
        content.foregroundStyle(isChosen ? Paint.onAccent : .muted)
            .frame(width: Desk.tile, height: Desk.tile)
            .background {
                RoundedRectangle(cornerRadius: Desk.tileCorner)
                    .fill(isChosen ? Paint.accentFill : .text)
                    .opacity(isChosen ? 1 : Desk.over)
            }
    }
}

struct DeskSide: View {
    @Environment(\.accessibilityReduceTransparency) private var isSolid
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        Group {
            if isSolid || contrast == .increased {
                Rectangle().fill(Paint.panel)
            } else {
                SidebarGlass()
                    .overlay(Paint.canvas.color(scheme).opacity(Desk.held))
                    .overlay {
                        LinearGradient(
                            colors: Desk.shades.map { Paint.shade.color(scheme).opacity($0) },
                            startPoint: .top, endPoint: .bottom)
                    }
            }
        }
        .ignoresSafeArea()
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

/// Ask the window server to diffuse the desktop behind this column only.
private struct SidebarGlass: NSViewRepresentable {
    func makeNSView(context: Context) -> NSVisualEffectView {
        let effect = NSVisualEffectView()
        effect.material = .sidebar
        effect.blendingMode = .behindWindow
        effect.state = .followsWindowActiveState
        return effect
    }

    func updateNSView(_ view: NSVisualEffectView, context: Context) {}
}

private struct DeskKeptUp: ViewModifier {
    let store: FactoryStore?
    func body(content: Content) -> some View {
        content.task(id: store?.id) {
            for need in [Need.bots, .projects, .runs, .asks] { store?.want(need) }
        }
    }
}
#endif
