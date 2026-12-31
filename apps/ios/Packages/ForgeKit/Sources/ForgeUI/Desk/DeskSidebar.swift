#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The factory at a glance: its chat and what waits, its projects, and its
/// bots. Those that are at something stand with what it is; the others wait
/// together as a row of faces, or each with its name where there are few.
struct DeskSidebar: View {
    let session: Session
    @Binding var chosen: DeskPlace?
    let deleting: Deleting

    @State private var showsQuiet = false
    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        VStack(spacing: 0) {
            list
            pick(.settings) { DeskRow(name: "Settings", symbol: "gearshape.fill") }
                .keyboardShortcut(",")
                .padding(.horizontal, Desk.rowSides)
                .padding(.vertical, Space.s)
        }
        .background { DeskSide() }
        .safeAreaInset(edge: .top, spacing: 0) {
            VStack(spacing: 0) {
                HStack {
                    Spacer()
                    SidebarButton()
                }
                .padding(.horizontal, Desk.rowSides)
                .frame(height: Desk.head)
                .padding(.bottom, Space.m)
                .contentShape(.rect)
                .gesture(WindowDragGesture())
                DeskFactory(session: session)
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
            DeskRow(name: "Chat", symbol: "bubble.left.fill", isNew: store.hasNewsInFactorysChat)
        }
        pick(.waiting) {
            DeskRow(name: "Waiting for you", symbol: "tray.fill", count: store.waiting)
        }
        if store.isHere {
            pick(.results) { DeskRow(name: "Results", symbol: "photo.fill") }
        }
        pick(.activity) { DeskRow(name: "Activity", symbol: "waveform.path.ecg") }
        if store.isHere {
            pick(.knowledge) { DeskRow(name: "Knowledge", symbol: "book.closed.fill") }
        }
        pick(.used) { DeskRow(name: "Used", symbol: "chart.bar.fill") }

        DeskHeader(words: "Projects")
        projects(store.busyProjects, in: store)
        if !store.quietProjects.isEmpty {
            DeskQuiet(count: store.quietProjects.count, isOpen: $showsQuiet)
            if showsQuiet { projects(store.quietProjects, in: store) }
        }
        DeskNew(name: "New project") { begin(.newProject, in: store) }

        // Few bots all have a row, so that none moves as it begins to work.
        let rows = store.team.filter {
            store.team.count <= Desk.named || store.works($0) || $0.state != nil
        }
        let faces = store.team.filter { bot in !rows.contains { $0.id == bot.id } }
        DeskHeader(words: "Bots")
        ForEach(rows, id: \.id) { bot in
            pick(.bot(bot.id)) {
                DeskBotRow(
                    bot: bot, look: seen.looks[bot.id], works: store.works(bot),
                    on: store.run(of: bot).flatMap { $0.cardTitle ?? $0.routine })
            }
        }
        if !faces.isEmpty {
            DeskFaces(bots: faces, looks: seen.looks, chosen: $chosen)
        }
        DeskNew(name: "New bot") { begin(.newBot, in: store) }
    }

    private func projects(_ projects: [ProjectInfo], in store: FactoryStore) -> some View {
        ForEach(projects, id: \.name) { project in
            pick(.project(project.name)) {
                DeskProjectRow(project: project, isNew: store.hasNews(in: project.name))
            }
            .contextMenu {
                if store.isHere {
                    Button("Delete…", role: .destructive) { delete(project, in: store) }
                }
            }
        }
    }

    private func delete(_ project: ProjectInfo, in store: FactoryStore) {
        Task { await deleting.ask(project.name, in: store) }
    }

    private func pick(_ place: DeskPlace, @ViewBuilder row: () -> some View) -> some View {
        Button { chosen = place } label: { row() }
            .buttonStyle(DeskRowStyle(isChosen: chosen == place))
            .accessibilityAddTraits(chosen == place ? .isSelected : [])
    }
}

extension DeskSidebar {
    /// The factory's chat with the command in its prompt, for you to go on:
    /// the lead makes what you describe, once you said yes to it.
    private func begin(_ command: Command, in store: FactoryStore) {
        let words = "/\(command.rawValue) "
        chosen = .chat
        whereabouts.open = [:]
        let chat = store.chat(.lead)
        if !chat.draft.hasPrefix(words) { chat.draft = words + chat.draft }
        whereabouts.writeHere(on: .lead)
    }
}

/// The factory's name beside Forge's mark, and the others on this Mac.
private struct DeskFactory: View {
    let session: Session

    @Environment(\.chooseForge) private var chooseForge

    var body: some View {
        if let shown = session.shownFactory {
            Menu {
                ForEach(session.factories.value ?? [], id: \.id) { factory in
                    Button(inALine(factory.name)) { session.choose(factory.id) }
                }
                if let chooseForge {
                    Divider()
                    Button("Another Forge…", action: chooseForge.does)
                }
            } label: {
                HStack(spacing: Space.m) {
                    RoundedRectangle(cornerRadius: Fixed.diamondCorner)
                        .fill(Paint.accentFill)
                        .frame(width: Desk.mark, height: Desk.mark)
                        .rotationEffect(.degrees(45))
                        .frame(width: Space.lead, height: Desk.tile)
                    Text(verbatim: inALine(shown.name)).type(.headline).foregroundStyle(Paint.text)
                        .lineLimit(1)
                    Spacer(minLength: Space.s)
                    if (session.factories.value?.count ?? 0) > 1 || chooseForge != nil {
                        Image(systemName: "chevron.up.chevron.down")
                            .imageScale(.small)
                            .foregroundStyle(Paint.muted)
                    }
                }
            }
            .menuStyle(.button)
            .menuIndicator(.hidden)
            // As wide as the rows under it.
            .buttonStyle(DeskRowStyle())
            .padding(.horizontal, Desk.rowSides)
            .padding(.vertical, Space.s)
        }
    }
}

/// One of the factory's own pages, its symbol on a tile.
private struct DeskRow: View {
    let name: LocalizedStringKey
    let symbol: String
    var count = 0
    var isNew = false

    var body: some View {
        HStack(spacing: Space.m) {
            DeskTile {
                Image(systemName: symbol)
                    .imageScale(.small)
            }
            .frame(width: Space.lead)
            Text(name).type(.callout).foregroundStyle(Paint.text)
            Spacer(minLength: Space.s)
            if count > 0 {
                Text(count, format: .number)
                    .type(.caption)
                    .foregroundStyle(Paint.onAccent)
                    .padding(.horizontal, Fixed.countSides)
                    .frame(minWidth: Fixed.count, minHeight: Fixed.count)
                    .background(Paint.accentFill, in: .capsule)
            } else if isNew {
                DeskDot()
            }
        }
        .accessibilityElement(children: .combine)
    }
}

/// A project by its first letter, and how much is left in it.
private struct DeskProjectRow: View {
    let project: ProjectInfo
    let isNew: Bool

    var body: some View {
        let name = inALine(project.name)
        HStack(spacing: Space.m) {
            DeskTile {
                Text(verbatim: name.prefix(1).uppercased())
                    .type(.subheadlineSemibold)
            }
            .frame(width: Space.lead)
            Text(verbatim: name)
                .type(.callout)
                .foregroundStyle(Paint.text)
                .fontWeight(isNew ? .semibold : .regular)
                .lineLimit(1)
            Spacer(minLength: Space.s)
            if project.waits {
                Text("needs you").type(.footnote).foregroundStyle(Paint.accentFill)
            } else if let left = project.left {
                Text(verbatim: left).type(.footnote).foregroundStyle(Paint.muted).fixedSize()
            }
        }
        .accessibilityElement(children: .combine)
    }
}

private struct DeskNew: View {
    let name: LocalizedStringKey
    let act: () -> Void

    var body: some View {
        Button(action: act) {
            HStack(spacing: Space.m) {
                Image(systemName: "plus")
                    .imageScale(.small)
                    .frame(width: Space.lead, height: Desk.tile)
                Text(name).type(.callout)
                Spacer(minLength: 0)
            }
            .foregroundStyle(Paint.muted)
        }
        .buttonStyle(DeskRowStyle())
    }
}

/// How many projects nothing goes on in. They open under it.
private struct DeskQuiet: View {
    let count: Int
    @Binding var isOpen: Bool

    @Environment(\.accessibilityReduceMotion) private var isStill

    var body: some View {
        Button {
            withAnimation(isStill ? nil : Desk.quick) { isOpen.toggle() }
        } label: {
            HStack(spacing: Space.m) {
                Image(systemName: "chevron.right")
                    .imageScale(.small)
                    .rotationEffect(.degrees(isOpen ? 90 : 0))
                    .frame(width: Space.lead, height: Desk.tile)
                Text(verbatim: "\(count) quiet").type(.callout)
                Spacer(minLength: 0)
            }
            .foregroundStyle(Paint.muted)
        }
        .buttonStyle(DeskRowStyle())
        .accessibilityValue(Text(isOpen ? "open" : "closed"))
    }
}

/// A bot at something: its face, and what it's at.
private struct DeskBotRow: View {
    let bot: BotInfo
    let look: Look?
    let works: Bool
    let on: String?

    var body: some View {
        let state = works ? Standing.working : bot.state
        HStack(spacing: Space.m) {
            FaceView(look: look, pixel: Pixel.row, works: works, isAwake: true)
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: Space.s) {
                    Text(verbatim: inALine(bot.id)).type(.callout).foregroundStyle(Paint.text).lineLimit(1)
                    Spacer(minLength: Space.s)
                    if state == .asksYou {
                        Text("needs you").type(.footnote).foregroundStyle(Paint.text)
                    } else if let state {
                        SecondLineView(line: SecondLine(.status(state)))
                    }
                }
                if let on {
                    Text(verbatim: inALine(on))
                        .type(.footnote)
                        .foregroundStyle(Paint.muted)
                        .lineLimit(1)
                }
            }
        }
        .accessibilityElement(children: .combine)
    }
}

/// The bots that are free, side by side.
private struct DeskFaces: View {
    let bots: [BotInfo]
    let looks: Looks
    @Binding var chosen: DeskPlace?

    var body: some View {
        LazyVGrid(
            columns: [GridItem(.adaptive(minimum: Space.lead), spacing: Space.s, alignment: .leading)],
            alignment: .leading, spacing: Space.s
        ) {
            ForEach(bots, id: \.id) { bot in
                let name = inALine(bot.id)
                Button { chosen = .bot(bot.id) } label: {
                    DeskFace(look: looks[bot.id], isChosen: chosen == .bot(bot.id))
                }
                .buttonStyle(.plain)
                .hovered(wider: Space.xs)
                .help(Text(verbatim: name))
                .accessibilityLabel(Text(verbatim: name))
            }
        }
        // Under the faces of the rows over them.
        .padding(.horizontal, Desk.halo)
        .padding(.vertical, Space.xs)
    }
}

// MARK: Its parts

private struct DeskHeader: View {
    let words: LocalizedStringKey

    var body: some View {
        Text(words)
            .type(.caption)
            .foregroundStyle(Paint.muted)
            .padding(.leading, Desk.halo)
            .padding(.top, Space.l)
            .padding(.bottom, Space.xs)
            .accessibilityAddTraits(.isHeader)
    }
}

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

/// A free bot's face, whole.
private struct DeskFace: View {
    let look: Look?
    let isChosen: Bool

    var body: some View {
        FaceView(look: look, pixel: Pixel.row, isAwake: true)
            .background {
                if isChosen {
                    RoundedRectangle(cornerRadius: Desk.rowCorner).fill(Paint.text).opacity(Desk.chosen)
                        .padding(-Space.xs)
                }
            }
    }
}

private struct DeskDot: View {
    var body: some View {
        Circle()
            .fill(Paint.accentFill)
            .frame(width: Fixed.unread, height: Fixed.unread)
            .accessibilityLabel(Text("new messages"))
    }
}

/// The sidebar's ground: the Mac's own material, with a light blue shade
/// from its top.
private struct DeskSide: View {
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        Rectangle()
            .fill(.ultraThinMaterial)
            .overlay {
                // The canvas holds back the colors of what's behind the window.
                Paint.canvas.color(scheme).opacity(Desk.held)
                LinearGradient(
                    colors: Desk.shades.map { Paint.shade.color(scheme).opacity($0) },
                    startPoint: .top, endPoint: .bottom)
            }
            .ignoresSafeArea()
    }
}

/// A list that goes on past an edge fades there, as nothing else says that it
/// does. A fade in the ground's color would show on the Mac's material.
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

/// Keeps what the sidebar shows up to date, whatever is beside it.
private struct DeskKeptUp: ViewModifier {
    let store: FactoryStore?

    func body(content: Content) -> some View {
        content.task(id: store?.id) {
            for need in [Need.bots, .projects, .runs, .asks] { store?.want(need) }
        }
    }
}
#endif
