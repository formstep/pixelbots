#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The lead is home, fixed above the rest of the bots and the projects.
struct DeskSidebar: View {
    let session: Session
    @Binding var chosen: DeskPlace?
    let deleting: Deleting
    let project: String?
    let chatIsOpen: Bool
    let shownBot: String?

    @State private var showsQuiet = false
    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.accessibilityReduceMotion) private var isStill

    var body: some View {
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
            if let store = session.shown {
                DeskSidebarHeading(words: "Bots", adding: "New bot", open: { chosen = .bots }) {
                    begin(.newBot, in: store)
                }
                .padding(.horizontal, Desk.rowSides)
                if let lead = store.lead {
                    Button { chosen = .chat } label: {
                        DeskSidebarBot(
                            bot: lead, look: store.looks[lead.id], works: store.works(lead),
                            needsYou: store.waitingAsks.contains { $0.requestedBy == lead.id },
                            count: store.waiting)
                    }
                    .buttonStyle(DeskRowStyle(isChosen: chatIsOpen))
                    .accessibilityAddTraits(chatIsOpen ? .isSelected : [])
                    .keyboardShortcut("1")
                    .accessibilityLabel(Text(verbatim: "\(inALine(lead.id)), chat, \(store.waiting) waits for you"))
                    .padding(.horizontal, Desk.rowSides)
                }
                list(store)
            } else {
                Spacer()
            }
        }
        .background { DeskSide() }
        .toolbar(removing: .sidebarToggle)
        .ignoresSafeArea(.container, edges: .top)
        .modifier(DeskKeptUp(store: session.shown))
    }

    private func list(_ store: FactoryStore) -> some View {
        TimelineView(.periodic(from: .now, by: KeptUp.tick)) { _ in
            let waiting = Set(store.waitingAsks.compactMap {
                AskPage($0, store.place(of: $0), store.leader, session.moment).bot
            })
            let working = Set(store.team.filter { store.works($0) }.map(\.id))
            let projectBots = Set(store.projects.value?.first { $0.name == project }?.bots ?? [])
            let team = DeskTeam(store.team, lead: store.lead?.id, projectBots: projectBots, working: working, waiting: waiting)
            ScrollView {
                VStack(alignment: .leading, spacing: Desk.divide) {
                    ForEach(team.large, id: \.id) { bot in
                        Button { chosen = .bot(bot.id) } label: {
                            DeskSidebarBot(
                                bot: bot, look: store.looks[bot.id], works: working.contains(bot.id),
                                needsYou: waiting.contains(bot.id) || bot.state?.mark == .asks,
                                under: store.run(of: bot).flatMap { $0.cardTitle ?? $0.routine } ?? bot.description)
                        }
                        .buttonStyle(DeskRowStyle(isChosen: shownBot == bot.id))
                        .accessibilityAddTraits(shownBot == bot.id ? .isSelected : [])
                        .deletes(.bot(bot.id), by: deleting, in: store)
                        .transition(.opacity.combined(with: .scale))
                    }
                    if !team.small.isEmpty {
                        LazyVGrid(
                            columns: [GridItem(.adaptive(minimum: Space.lead), spacing: Space.s)],
                            alignment: .leading, spacing: Space.s
                        ) {
                            ForEach(team.small, id: \.id) { bot in
                                Button { chosen = .bot(bot.id) } label: {
                                    FaceView(look: store.looks[bot.id], pixel: Pixel.name, isAwake: true)
                                        .frame(width: Space.lead, height: Space.lead)
                                }
                                .buttonStyle(.plain)
                                .hovered(wider: 0)
                                .help(Text(verbatim: inALine(bot.id)))
                                .accessibilityLabel(Text(verbatim: inALine(bot.id)))
                                .accessibilityAddTraits(shownBot == bot.id ? .isSelected : [])
                                .deletes(.bot(bot.id), by: deleting, in: store)
                            }
                        }
                        .padding(.horizontal, Desk.halo)
                        .padding(.vertical, Space.s)
                    }
                    DeskSidebarHeading(words: "Projects", adding: "New project") { begin(.newProject, in: store) }
                    projects(store.busyProjects, in: store)
                    if !store.quietProjects.isEmpty {
                        DeskQuiet(count: store.quietProjects.count, isOpen: $showsQuiet)
                        if showsQuiet { projects(store.quietProjects, in: store) }
                    }
                }
                .padding(.horizontal, Desk.rowSides)
                .padding(.bottom, Space.l)
                .animation(isStill ? nil : Desk.moves, value: team.large.map(\.id))
            }
            .scrollIndicators(.never)
        }
    }

    private func projects(_ projects: [ProjectInfo], in store: FactoryStore) -> some View {
        ForEach(projects, id: \.name) { info in
            Button { chosen = .project(info.name) } label: {
                Text(verbatim: inALine(info.name)).type(.body).foregroundStyle(Paint.text)
                    .lineLimit(1).frame(height: Desk.tile, alignment: .leading)
            }
            .buttonStyle(DeskRowStyle(isChosen: project == info.name && shownBot == nil))
            .accessibilityAddTraits(project == info.name && shownBot == nil ? .isSelected : [])
            .deletes(.project(info.name), by: deleting, in: store)
        }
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

private struct DeskFactory: View {
    let session: Session
    @Binding var chosen: DeskPlace?
    @Environment(\.chooseForge) private var chooseForge

    var body: some View {
        if let shown = session.shownFactory {
            Menu {
                if let work = session.shownWork { WorkMenuItem(work: work) }
                Button { chosen = .used } label: {
                    Label { Text("Used today") } icon: { Symbol.used.drawn(Desk.icon) }
                }
                Button { chosen = .settings } label: {
                    Label { Text("Settings") } icon: { Symbol.settings.drawn(Desk.icon) }
                }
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
                    Text(verbatim: inALine(shown.name)).type(.headline).foregroundStyle(Paint.text).lineLimit(1)
                    Spacer(minLength: Space.s)
                    Symbol.menu.drawn(Desk.icon).foregroundStyle(Paint.muted)
                }
                .frame(height: Desk.tile)
            }
            .accessibilityLabel(Text(verbatim: inALine(shown.name)))
            .menuStyle(.button).menuIndicator(.hidden).buttonStyle(DeskRowStyle())
            .padding(.horizontal, Desk.rowSides).padding(.vertical, Space.s)
        }
    }
}

private struct DeskSidebarBot: View {
    let bot: BotInfo
    let look: Look?
    let works: Bool
    let needsYou: Bool
    var count = 0
    var under: String?
    @Environment(\.measures) private var measures

    var body: some View {
        HStack(spacing: Space.m) {
            FaceView(look: look, pixel: Pixel.row, works: works, isAwake: true)
                .frame(width: Space.lead, height: Space.lead)
            VStack(alignment: .leading, spacing: 0) {
                Text(verbatim: inALine(bot.id)).type(.body).foregroundStyle(Paint.text).lineLimit(1)
                if let under, !under.isEmpty {
                    Text(verbatim: flowing(under)).type(.footnote).foregroundStyle(Paint.muted).lineLimit(1)
                }
            }
            Spacer(minLength: Space.s)
            if count == 0 && (needsYou || works || bot.state?.mark == .failed) {
                (needsYou ? Symbol.waits : works ? .works : .failed).drawn(marking: .footnote, measures)
                    .foregroundStyle(needsYou ? Paint.accentFill : works ? .good : .failed)
                    .livingMarks(!needsYou && works)
                    .help(Text(needsYou ? "needs you" : works ? "working" : "got stuck"))
                    .accessibilityLabel(Text(needsYou ? "needs you" : works ? "working" : "got stuck"))
            }
            if count > 0 {
                Text(count, format: .number).type(.caption).foregroundStyle(Paint.onAccent)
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
        Button { withAnimation(isStill ? nil : Desk.quick) { isOpen.toggle() } } label: {
            HStack(spacing: Space.s) {
                Text(verbatim: "\(count) quiet").type(.body)
                Symbol.opens.drawn(Desk.icon).rotationEffect(.degrees(isOpen ? 90 : 0))
                Spacer(minLength: 0)
            }
            .frame(height: Desk.tile).foregroundStyle(Paint.muted)
        }
        .buttonStyle(DeskRowStyle()).accessibilityValue(Text(isOpen ? "open" : "closed"))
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

private struct DeskSide: View {
    @Environment(\.colorScheme) private var scheme
    var body: some View {
        Rectangle().fill(.ultraThinMaterial).overlay {
            Paint.canvas.color(scheme).opacity(Desk.held)
            LinearGradient(colors: Desk.shades.map { Paint.shade.color(scheme).opacity($0) }, startPoint: .top, endPoint: .bottom)
        }.ignoresSafeArea()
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
