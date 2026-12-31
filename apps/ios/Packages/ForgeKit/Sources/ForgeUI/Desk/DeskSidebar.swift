#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// One way into the factory: the chat, results, projects and bots.
struct DeskSidebar: View {
    let session: Session
    @Binding var chosen: DeskPlace?
    let deleting: Deleting

    @State private var showsQuiet = false
    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        list
            .background { DeskSide() }
            .safeAreaInset(edge: .top, spacing: 0) {
                VStack(spacing: 0) {
                    HStack {
                        Spacer()
                        SidebarButton()
                    }
                    .padding(.horizontal, Desk.rowSides)
                    .frame(height: Desk.head)
                    .padding(.bottom, Space.s)
                    .contentShape(.rect)
                    .gesture(WindowDragGesture())
                    DeskFactory(session: session, chosen: $chosen)
                }
            }
            .toolbar(removing: .sidebarToggle)
            .ignoresSafeArea(.container, edges: .top)
            .modifier(DeskKeptUp(store: session.shown))
    }

    private var list: some View {
        TimelineView(.periodic(from: .now, by: KeptUp.tick)) { _ in
            ScrollView {
                VStack(alignment: .leading, spacing: Desk.divide) {
                    if let store = session.shown { rows(store) }
                }
                .padding(.horizontal, Desk.rowSides)
                .padding(.bottom, Space.l)
            }
            .scrollIndicators(.never)
            .modifier(FadesOff())
        }
    }

    @ViewBuilder
    private func rows(_ store: FactoryStore) -> some View {
        let seen = Seen(store, at: session.moment, isAway: session.reach != nil)
        pick(.chat) {
            DeskRow(name: "Chat", symbol: "bubble.left", count: store.waiting)
        }
        if store.isHere {
            pick(.results) { DeskRow(name: "Results", symbol: "photo") }
        }
        DeskSidebarHeading(words: "Projects", adding: "New project") { begin(.newProject, in: store) }
        projects(store.busyProjects, in: store)
        if !store.quietProjects.isEmpty {
            DeskQuiet(count: store.quietProjects.count, isOpen: $showsQuiet)
            if showsQuiet { projects(store.quietProjects, in: store) }
        }
        DeskSidebarHeading(words: "Bots", adding: "New bot", open: { chosen = .bots }) {
            begin(.newBot, in: store)
        }
        ForEach(store.team.filter { $0.id != store.lead?.id }, id: \.id) { bot in
            pick(.bot(bot.id)) {
                DeskBotRow(
                    bot: bot, look: seen.looks[bot.id], works: store.works(bot),
                    needsYou: store.waitingAsks.contains {
                        AskPage($0, store.place(of: $0), store.leader, seen.moment).bot == bot.id
                    } || bot.state?.mark == .asks)
            }
            .deletes(.bot(bot.id), by: deleting, in: store)
        }
    }

    private func projects(_ projects: [ProjectInfo], in store: FactoryStore) -> some View {
        ForEach(projects, id: \.name) { project in
            pick(.project(project.name)) {
                Text(verbatim: inALine(project.name))
                    .type(.body)
                    .foregroundStyle(Paint.text)
                    .lineLimit(1)
                    .frame(height: Desk.tile, alignment: .leading)
            }
            .deletes(.project(project.name), by: deleting, in: store)
        }
    }

    private func pick(_ place: DeskPlace, @ViewBuilder row: () -> some View) -> some View {
        Button { chosen = place } label: { row() }
            .buttonStyle(DeskRowStyle(isChosen: chosen == place))
            .accessibilityAddTraits(chosen == place ? .isSelected : [])
    }

    private func begin(_ command: Command, in store: FactoryStore) {
        let words = "/\(command.rawValue) "
        chosen = .chat
        whereabouts.open = [:]
        let chat = store.chat(.lead)
        if !chat.draft.hasPrefix(words) { chat.draft = words + chat.draft }
        whereabouts.writeHere(on: .lead)
    }
}

/// The factory's menu holds the less frequent destinations. A factory-wide
/// pause will join it only when forged can actually pause all work (#330).
private struct DeskFactory: View {
    let session: Session
    @Binding var chosen: DeskPlace?

    @Environment(\.chooseForge) private var chooseForge

    var body: some View {
        if let shown = session.shownFactory {
            Menu {
                Button("Used today", systemImage: "chart.pie") { chosen = .used }
                Button("Settings", systemImage: "gearshape") { chosen = .settings }
                    .keyboardShortcut(",")
                let others = (session.factories.value ?? []).filter { $0.id != shown.id }
                if !others.isEmpty {
                    Divider()
                    ForEach(others, id: \.id) { factory in
                        Button(inALine(factory.name)) { session.choose(factory.id) }
                    }
                }
                if let chooseForge {
                    Divider()
                    Button("Another factory…", action: chooseForge.does)
                }
            } label: {
                HStack(spacing: Space.m) {
                    Text(verbatim: inALine(shown.name)).type(.headline).foregroundStyle(Paint.text)
                        .lineLimit(1)
                    Spacer(minLength: Space.s)
                    Image(systemName: "chevron.down")
                        .imageScale(.small)
                        .foregroundStyle(Paint.muted)
                }
                .frame(height: Desk.tile)
            }
            .accessibilityLabel(Text(verbatim: inALine(shown.name)))
            .menuStyle(.button)
            .menuIndicator(.hidden)
            .buttonStyle(DeskRowStyle())
            .padding(.horizontal, Desk.rowSides)
            .padding(.vertical, Space.s)
        }
    }
}

private struct DeskRow: View {
    let name: LocalizedStringKey
    let symbol: String
    var count = 0

    var body: some View {
        HStack(spacing: Space.m) {
            Image(systemName: symbol)
                .foregroundStyle(Paint.muted)
                .frame(width: Desk.tile, height: Desk.tile)
            Text(name).type(.body).foregroundStyle(Paint.text)
            Spacer(minLength: Space.s)
            if count > 0 {
                Text(count, format: .number)
                    .type(.caption)
                    .foregroundStyle(Paint.onAccent)
                    .padding(.horizontal, Fixed.countSides)
                    .frame(minWidth: Fixed.count, minHeight: Fixed.count)
                    .background(Paint.accentFill, in: .capsule)
            }
        }
        .accessibilityElement(children: .combine)
    }
}

private struct DeskQuiet: View {
    let count: Int
    @Binding var isOpen: Bool

    @Environment(\.accessibilityReduceMotion) private var isStill

    var body: some View {
        Button {
            withAnimation(isStill ? nil : Desk.quick) { isOpen.toggle() }
        } label: {
            HStack(spacing: Space.s) {
                Text(verbatim: "\(count) quiet").type(.body)
                Image(systemName: "chevron.right")
                    .imageScale(.small)
                    .rotationEffect(.degrees(isOpen ? 90 : 0))
                Spacer(minLength: 0)
            }
            .frame(height: Desk.tile)
            .foregroundStyle(Paint.muted)
        }
        .buttonStyle(DeskRowStyle())
        .accessibilityValue(Text(isOpen ? "open" : "closed"))
    }
}

private struct DeskBotRow: View {
    let bot: BotInfo
    let look: Look?
    let works: Bool
    let needsYou: Bool

    @Environment(\.measures) private var measures

    var body: some View {
        HStack(spacing: Space.m) {
            FaceView(look: look, pixel: Pixel.row, works: works, isAwake: true)
            Text(verbatim: inALine(bot.id)).type(.body).foregroundStyle(Paint.text).lineLimit(1)
            Spacer(minLength: Space.s)
            if needsYou || works {
                (needsYou ? Symbol.waits : .works).drawn(marking: .footnote, measures)
                    .foregroundStyle(needsYou ? Paint.accentFill : .good)
                    .livingMarks(!needsYou && works)
                    .help(Text(needsYou ? "needs you" : "working"))
                    .accessibilityLabel(Text(needsYou ? "needs you" : "working"))
            }
        }
        .accessibilityElement(children: .combine)
    }
}

/// Shared by Settings and the administrative pages, not the sidebar's rows.
struct DeskTile<Content: View>: View {
    @ViewBuilder let content: Content

    @Environment(\.isDeskChosen) private var isChosen

    var body: some View {
        content
            .foregroundStyle(isChosen ? Paint.onAccent : .muted)
            .frame(width: Desk.tile, height: Desk.tile)
            .background {
                let shape = RoundedRectangle(cornerRadius: Desk.tileCorner)
                if isChosen {
                    shape.fill(Paint.accentFill)
                } else {
                    shape.fill(Paint.text).opacity(Desk.over)
                }
            }
    }
}

private struct DeskSide: View {
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        Rectangle()
            .fill(.ultraThinMaterial)
            .overlay {
                Paint.canvas.color(scheme).opacity(Desk.held)
                LinearGradient(
                    colors: Desk.shades.map { Paint.shade.color(scheme).opacity($0) },
                    startPoint: .top, endPoint: .bottom)
            }
            .ignoresSafeArea()
    }
}

private struct FadesOff: ViewModifier {
    private struct Edges: Equatable {
        var top = false
        var foot = false
    }

    @State private var goesOn = Edges()

    func body(content: Content) -> some View {
        content
            .onScrollGeometryChange(for: Edges.self) {
                Edges(
                    top: $0.contentOffset.y + $0.contentInsets.top >= Space.hair,
                    foot: $0.contentSize.height - $0.visibleRect.maxY >= Space.hair)
            } action: { goesOn = $1 }
            .mask {
                VStack(spacing: 0) {
                    edge(goesOn.top, from: .top)
                    Color.black
                    edge(goesOn.foot, from: .bottom)
                }
                .animation(Desk.quick, value: goesOn)
            }
    }

    private func edge(_ fades: Bool, from side: UnitPoint) -> some View {
        LinearGradient(
            colors: [.black.opacity(fades ? 0 : 1), .black], startPoint: side,
            endPoint: side == .top ? .bottom : .top
        )
        .frame(height: Space.xl)
    }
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
