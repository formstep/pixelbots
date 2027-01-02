#if os(macOS)
import AppKit
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The Mac app's window: the factory at the side, and what's chosen there
/// beside it. The screens are the iPhone app's own.
public struct DeskView: View {
    let session: Session
    private let first: DeskPlace

    @State private var whereabouts: Whereabouts
    @State private var chosen: DeskPlace?
    @State private var enlarged: Enlarged?
    @State private var pictureAnswers: AnswerInteraction?
    @State private var installing: Installing?
    @State private var aside: DeskAside?
    @State private var deleting = Deleting()
    /// A card shown over the first place, for a script that takes pictures.
    private let pushed: Place?
    private let ask: Int?
    /// `chat:/new`: what's in the prompt then.
    private let draft: String?
    @State private var columns = NavigationSplitViewVisibility.all

    /// `opening` is what's shown first, as `DeskPlace` reads it.
    public init(session: Session, opening: String? = nil) {
        self.init(session: session, opening: opening, whereabouts: Whereabouts())
    }

    init(session: Session, opening: String?, whereabouts: Whereabouts) {
        _whereabouts = State(initialValue: whereabouts)
        self.session = session
        ask = opening.flatMap { $0.hasPrefix("waiting:") ? Int($0.dropFirst(8)) : nil }
        first = opening.flatMap(DeskPlace.init) ?? .chat
        draft = opening.flatMap { $0.hasPrefix("chat:") ? String($0.dropFirst(5)) : nil }
        pushed = opening.flatMap(Place.init(written:))
    }

    public var body: some View {
        // Its column can't be put away by accident: what waits is there.
        NavigationSplitView(columnVisibility: $columns) {
            DeskSidebar(
                session: session, deleting: deleting, selection: sidebarSelection)
                .navigationSplitViewColumnWidth(
                    min: Desk.sidebar.least, ideal: Desk.sidebar.ideal, max: Desk.sidebar.most)
        } detail: {
            NavigationStack(path: path) {
                if let store = session.shown, let chosen {
                    DeskRoot(session: session, store: store, place: chosen)
                        .id(chosen)
                        .navigationDestination(for: Place.self) { place in
                            DeskPushed(session: session, store: store, place: place).asLargeAsTheWindow()
                        }
                } else if session.isHere, session.reach == nil, session.factories.value?.isEmpty == true {
                    DeskFirst(session: session)
                } else if session.isHere, session.reach?.kind == .macAway {
                    DeskAsleep(session: session)
                } else {
                    DeskWaits(session: session)
                }
            }
            .asLargeAsTheWindow()
            .safeAreaInset(edge: .bottom, spacing: 0) {
                if let store = receiptStore, whereabouts.afterSending(in: store) != nil {
                    DeskReceipt(store: store)
                }
            }
        }
        .monospacedDigit()
        .tint(Paint.accentFill)
        .environment(whereabouts)
        .environment(\.factoryWorkSession, session)
        .environment(\.isDesk, true)
        .environment(\.device, device)
        .environment(\.reached, session.reach.map { Reached(reach: $0, session: session) })
        .environment(\.run, Handed(does: run))
        .environment(\.deskConversation, Handed(does: talk))
        .environment(\.deskDestination, Handed(does: go))
        .environment(\.deskBackName, backName)
        .environment(\.openReference, Handed { @MainActor reference in
            switch reference {
            case .project(let name): go(to: .project(name))
            case .card(let number): whereabouts.open(.card(number))
            }
        })
        .environment(\.enlarge, Handed { picture.wrappedValue = $0 })
        .environment(
            \.sidebar,
            Binding(get: { columns != .detailOnly }, set: { columns = $0 ? .all : .detailOnly }))
        .background {
            // A native cancel shortcut works even when a pushed page has no
            // focused field. onExitCommand alone depends on that focus tree.
            if whereabouts.open[whereabouts.tab]?.isEmpty == false {
                Button("Back") { whereabouts.open[whereabouts.tab]?.removeLast() }
                    .keyboardShortcut(.cancelAction)
                    .hidden()
                    .accessibilityHidden(true)
            }
        }
        .disabled(enlarged != nil)
        .accessibilityHidden(enlarged != nil)
        .overlay { EnlargedView(shown: picture) }
        .onDisappear { picture.wrappedValue = nil }
        .animation(Motion.fade, value: enlarged)
        .frame(minWidth: Desk.leastWindow.width, minHeight: Desk.leastWindow.height)
        .onChange(of: session.shown?.id, initial: true) { _, shown in
            whereabouts.show(shown)
            chosen = first
            whereabouts.ask = ask
            if let draft, let store = session.shown {
                store.chat(.lead).draft = draft
                whereabouts.writeHere(on: .lead)
            }
        }
        .onChange(of: chosen) { before, _ in
            whereabouts.open = [:]
            // Once the first place is there: the stack forgets what's pushed
            // while it's made.
            if before == nil, let pushed {
                Task {
                    try? await Task.sleep(for: .milliseconds(500))
                    whereabouts.push(pushed)
                }
            }
        }
        // Deleted here or in the shell, it's left for the factory's chat.
        .onChange(of: projects) { before, now in
            if let open = chosen?.project, before.contains(open), !now.contains(open) { go(to: .chat) }
        }
        .onChange(of: bots) { before, now in
            if let open = chosen?.bot, before.contains(open), !now.contains(open) { go(to: .chat) }
        }
        // Outside of the environment above, so it's told the device.
        .modifier(
            DeskDeleting(
                deleting: deleting, store: session.shown, open: whereabouts.deletable(at: chosen), device: device))
        .onExitCommand {
            guard enlarged == nil else { return }
            if whereabouts.open[whereabouts.tab]?.isEmpty == false {
                whereabouts.open[whereabouts.tab]?.removeLast()
            }
        }
        .task { session.start() }
        // The Dock says it while the window is behind others.
        .onChange(of: session.waitingInAll, initial: true) { _, waits in
            NSApp?.dockTile.badgeLabel = waits == 0 ? nil : String(waits)
        }
        .sheet(item: $aside) { aside in
            if let store = session.shown {
                switch aside {
                case .putBack: DeskPutBack(session: session, store: store) { self.aside = nil }
                case .about: DeskAbout(session: session, store: store) { self.aside = nil }
                }
            }
        }
        .sheet(item: $installing) { installing in
            DeskTemplate(installing: installing) { self.installing = nil }
        }
    }

    /// Set the dispatch gate in the same action that opens or closes the
    /// picture, not a later onChange. The question stays mounted underneath.
    private var picture: Binding<Enlarged?> {
        Binding {
            enlarged
        } set: { shown in
            if shown != nil, pictureAnswers == nil { pictureAnswers = session.shown?.answerInteraction }
            pictureAnswers?.isEnlarged = shown != nil
            enlarged = shown
            if shown == nil { pictureAnswers = nil }
        }
    }

    private var backName: String {
        let path = whereabouts.open[whereabouts.tab] ?? []
        if path.count > 1 {
            switch path[path.count - 2] {
            case .project(let name), .chat(let name), .projectResults(let name): return inALine(name)
            case .file(_, let name): return inALine(name)
            case .document(_, let id): return session.shown?.shelf.documents.value?.first { $0.id == id }?.title ?? "File"
            case .bot(let name), .old(let name): return inALine(name)
            case .card(let number), .originalCard(let number), .asked(let number):
                return (session.shown?[card: number].value?.card.title).map(inALine) ?? "Work"
            case .factorysChat: return session.shown?.lead?.id ?? "Chat"
            default: return "Back"
            }
        }
        switch chosen {
        case .chat: return session.shown?.lead?.id ?? "Chat"
        case .project(let name), .board(let name), .files(let name), .projectResults(let name): return inALine(name)
        case .bot(let name): return inALine(name)
        case .knowledge: return "Knowledge"
        case .settings: return "Settings"
        case .memory: return DeskBotDetail.memory.rawValue
        case .about: return DeskBotDetail.about.rawValue
        case .routines: return "Routines"
        case .used: return "Used today"
        case .bots, .activity: return "Bots"
        case nil: return "Back"
        }
    }

    private var receiptStore: FactoryStore? {
        if let place = whereabouts.open[whereabouts.tab]?.last {
            switch place {
            case .conversation, .factorysChat, .ask, .questions: return nil
            // Their own prompt has it.
            case .card, .originalCard, .asked, .project, .chat, .next, .bot, .old, .activity, .runs, .run, .message, .quiet: return nil
            default: return session.shown
            }
        }
        switch chosen {
        case .chat, .activity, .bots, .project, .board, .bot: return nil
        default: return session.shown
        }
    }

    /// Match the front page, even when it was opened from a link in Chat.
    private var sidebarSelection: DeskPlace? {
        guard let page = whereabouts.open[whereabouts.tab]?.last else { return chosen }
        switch page {
        case .bot(let name), .old(let name), .botDetail(let name, _): return .bot(name)
        case .project(let name), .chat(let name), .next(let name), .projectResults(let name): return .project(name)
        case .file(let project, _), .document(let project, _): return .project(project)
        case .card(let number), .originalCard(let number), .asked(let number):
            return (session.shown?[card: number].value?.card.project ?? chosen?.project).map(DeskPlace.project)
        case .run(let number):
            guard let run = session.shown?.runs.value?.first(where: { $0.number == number }),
                  let card = run.card else { return .bots }
            return (session.shown?[card: card].value?.card.project ?? chosen?.project).map(DeskPlace.project)
        case .factorysChat, .conversation(.lead): return .chat
        case .activity, .runs: return .bots
        default: return nil
        }
    }

    private var device: Device { session.isHere ? .here : .away }

    private var projects: [String] { (session.shown?.projects.value ?? []).map(\.name) }
    private var bots: [String] { (session.shown?.bots.value ?? []).map(\.id) }

    private func talk(_ opening: DeskConversation) {
        go(to: .chat)
        whereabouts.ask = opening.question
        whereabouts.deskFile = opening.file
        guard let store = session.shown else { return }
        let chat = store.chat(.lead)
        if !opening.words.isEmpty, !chat.draft.hasPrefix(opening.words) {
            chat.draft = opening.words + chat.draft
        }
        whereabouts.writeHere(on: .lead)
    }

    /// Goes where a command says, or has it done. Gives why it can't be.
    private func run(_ called: Called, in store: FactoryStore) -> String? {
        if !store.isHere, called.command.isForThisMac {
            return "/\(called.command.rawValue) works on the Mac that runs Pixelbots."
        }
        switch called.command {
        case .chat: go(to: .chat)
        case .waiting:
            whereabouts.questions(in: store).open(whereabouts.ask.map(QuestionID.ask) ?? whereabouts.leftRun.map(QuestionID.run))
            go(to: .chat)
        case .activity: go(to: .activity)
        case .results: return "Open a project's Done to see what is finished."
        case .knowledge: go(to: .knowledge)
        case .used: go(to: .used)
        case .settings: go(to: .settings)
        case .board: go(to: .board(called.words))
        case .files: go(to: .files(called.words))
        case .memory: go(to: .memory(called.words))
        case .newProject, .newBot:
            let asks = called.asks(bots: store.bots.value ?? [], lead: store.lead?.id)
            switch asks {
            case .success(let asks):
                go(to: .chat)
                Task { _ = await store.send(asks, to: .lead) }
            case .failure(let why): return why.said
            case nil: break
            }
        case .install: installing = store.installing(called.words)
        case .putBack: aside = .putBack
        case .about: aside = .about
        case .pause, .resume:
            go(to: .routines)
            Task { _ = await store.set(routinesPaused: called.command == .pause) }
        }
        return nil
    }

    private func go(to place: DeskPlace) {
        whereabouts.open = [:]
        chosen = place
    }

    private var path: Binding<[Place]> {
        Binding(
            get: { whereabouts.open[whereabouts.tab] ?? [] },
            set: { whereabouts.open[whereabouts.tab] = $0 })
    }
}

extension Place {
    /// `card:85`, `run:145`: one a script that takes pictures opens at once.
    fileprivate init?(written: String) {
        let parts = written.split(separator: ":", maxSplits: 1).map(String.init)
        switch (parts.first, parts.dropFirst().first) {
        case ("card", let number?): self = Int(number).map(Place.card) ?? .runs
        case ("run", let number?): self = Int(number).map(Place.run) ?? .runs
        case ("routine", let name?): self = .routine(name)
        case ("runs", nil): self = .runs
        default: return nil
        }
    }
}

/// What the sidebar opens.
enum DeskPlace: Hashable {
    /// The factory's chat, where the lead answers.
    case chat
    case activity
    case bots
    case used
    case routines
    /// All the accepted results of this project, from its Done section.
    case projectResults(String)
    /// The documents all projects share.
    case knowledge
    case settings
    case project(String)
    case board(String)
    case files(String)
    case bot(String)
    case memory(String)
    case about(String)

    /// The project whose chat, board or files it is.
    var project: String? {
        switch self {
        case .project(let name), .board(let name), .files(let name), .projectResults(let name): name
        default: nil
        }
    }

    /// The bot whose work, memories or rules it is.
    var bot: String? {
        switch self {
        case .bot(let bot), .memory(let bot), .about(let bot): bot
        default: nil
        }
    }

    /// `waiting`, `board:shop`, `bot:qa`: how a script that takes pictures
    /// names one.
    init?(_ written: String) {
        let parts = written.split(separator: ":", maxSplits: 1).map(String.init)
        switch (parts.first, parts.dropFirst().first) {
        case ("chat", nil): self = .chat
        case ("waiting", nil): self = .chat
        case ("activity", nil): self = .activity
        case ("bots", nil): self = .bots
        case ("routines", nil): self = .routines
        case ("used", nil): self = .used
        case ("done", let name?): self = .projectResults(name)
        case ("knowledge", nil): self = .knowledge
        case ("settings", nil): self = .settings
        case ("files", let name?): self = .files(name)
        case ("memory", let name?): self = .memory(name)
        case ("about", let name?): self = .about(name)
        case ("project", let name?): self = .project(name)
        case ("board", let name?): self = .board(name)
        case ("bot", let name?): self = .bot(name)
        default: return nil
        }
    }
}

/// The first screen of what's chosen at the side.
private struct DeskRoot: View {
    let session: Session
    let store: FactoryStore
    let place: DeskPlace
    var body: some View {
        switch place {
        case .chat:
            ChatScreen(session: session, store: store, talk: .lead).onDesk("Chat")
        case .activity:
            DeskBot(session: session, store: store)
        case .bots:
            DeskBot(session: session, store: store)
        case .routines:
            RoutinesScreen(session: session, store: store, tab: .chats).onDesk("Routines")
        case .used:
            UsedScreen(session: session, store: store, tab: .chats).onDesk("Used today")
        case .projectResults(let name): DeskResults(session: session, store: store, project: name)
        case .project(let name): DeskProject(session: session, store: store, name: name)
        case .board(let name):
            DeskProject(session: session, store: store, name: name)
        case .files(let name):
            DeskFiles(session: session, store: store, project: name)
        case .knowledge: DeskKnowledge(session: session, store: store)
        case .settings: DeskSettings(session: session, store: store)
        case .bot(let bot): DeskBot(session: session, store: store, bot: bot)
        case .memory(let bot): DeskBotDetails(session: session, store: store, bot: bot, detail: .memory)
        case .about(let bot): DeskBotDetails(session: session, store: store, bot: bot, detail: .about)
        }
    }
}

/// Before the Mac said which factories it has.
private struct DeskWaits: View {
    let session: Session

    @Environment(\.chooseForge) private var chooseForge

    var body: some View {
        VStack(alignment: .leading, spacing: Space.m) {
            if let reach = session.reach {
                ReachLine(reach: reach, calendar: session.clock.calendar)
                    .frame(maxWidth: Desk.page)
            } else if let problem = session.factories.problem {
                FailureLine(words: flowing(problem)) { session.retry([]) }
            } else if session.factories.value?.isEmpty == true {
                EmptyGuidance(title: "No factories yet", next: "Create a factory on the Mac running Pixelbots.")
            }
            if let chooseForge, session.reach != nil || session.factories.value != nil {
                Button("Choose another Mac", action: chooseForge.does).buttonStyle(AnswerStyle())
            }
        }
        .frame(maxWidth: Desk.page, alignment: .leading)
        .padding(Space.xxxl)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Paint.canvas)
    }
}

extension View {
    /// The sidebar controls and the page title share a center line.
    func deskHeaderRow() -> some View {
        accessibilityElement(children: .contain)
            .frame(height: Desk.head)
            .padding(.top, Space.l)
            .padding(.bottom, Space.s)
    }

    /// A phone's screen in the window: no wider than is easy to read, on the
    /// same ground from side to side.
    @ViewBuilder
    func onDesk(
        _ title: String, wide: CGFloat = Desk.page, saysName: Bool = true,
        back: DeskBackButton? = nil, @ViewBuilder beside: () -> some View = { EmptyView() }
    ) -> some View {
        deskColumn(wide).underDeskHead(title, saysName: saysName, back: back, beside: beside)
    }

    /// Whatever it would need: the window asks for its least size at no width
    /// at all, where a long name is as tall as it has letters, and a page that
    /// says so stands out of the window at both ends.
    fileprivate func asLargeAsTheWindow() -> some View {
        frame(minWidth: 0, maxWidth: .infinity, minHeight: 0, maxHeight: .infinity)
    }

    /// In the middle of the window, and all of it scrolls.
    func deskColumn(_ wide: CGFloat = Desk.page) -> some View {
        // A bar would stand at the column's edge, in the middle of the window
        // and over a timeline's rail.
        scrollIndicators(.never).frame(maxWidth: wide).frame(maxWidth: .infinity)
    }

    /// The page's own head over it, in place of the window's bar: that one
    /// cuts the sidebar off, and in full screen it's grey.
    /// A page that says its name itself doesn't have it here too.
    func underDeskHead(
        _ title: String, saysName: Bool = true, back: DeskBackButton? = nil, @ViewBuilder beside: () -> some View
    ) -> some View {
        let beside = beside()
        return safeAreaInset(edge: .top, spacing: 0) { DeskHead(title: saysName ? title : "", back: back) { beside } }
            .background(Paint.canvas)
            .navigationTitle(Text(verbatim: title))
            .navigationBarBackButtonHidden()
            .toolbarBackgroundVisibility(.hidden, for: .windowToolbar)
            // Up beside the window's own three buttons.
            .ignoresSafeArea(.container, edges: .top)
    }
}

/// That Forge isn't reached, and the button that starts it where it only
/// isn't running.
private struct DeskReach: View {
    let reach: Reach
    let session: Session

    @State private var starting = Starting()
    @Environment(\.startsForge) private var startForge
    @Environment(\.isDogfoodWindow) private var isDogfood
    @Environment(\.device) private var device

    var body: some View {
        let asleep = device == .here && reach.kind == .macAway
        let start = asleep && !isDogfood ? startForge : nil
        HStack(spacing: Space.l) {
            ReachLine(reach: reach, calendar: session.clock.calendar, canStart: start != nil)
            Spacer(minLength: 0)
            if let start {
                Button("Start Pixelbots") { starting.start(start, session) }
                    .buttonStyle(AnswerStyle())
                    .disabled(starting.isOn)
            }
        }
        if let problem = starting.problem { FailureLine(words: flowing(problem)) }
    }
}

/// Where you are, the way back, and what the page has beside its name.
private struct DeskHead<Beside: View>: View {
    let title: String
    let back: DeskBackButton?
    @ViewBuilder let beside: Beside

    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.sidebar) private var sidebar
    @Environment(\.reached) private var reached
    @Environment(\.accessibilityReduceMotion) private var isStill
    @Environment(\.deskParentBot) private var parentBot
    @Environment(\.deskDestination) private var destination
    @Environment(\.deskBackName) private var backName

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            line
            if let reached {
                DeskReach(reach: reached.reach, session: reached.session)
                    .padding(.horizontal, Space.l)
                    .padding(.bottom, Space.s)
                    .transition(.opacity)
            }
        }
        .background(Paint.canvas)
        .animation(isStill ? nil : Motion.fade, value: reached == nil)
        .contentShape(.rect)
        .gesture(WindowDragGesture())
    }

    private var line: some View {
        HStack(spacing: Space.s) {
            if !sidebar.wrappedValue {
                SidebarButton().padding(.leading, Desk.lights)
            }
            if whereabouts.open[whereabouts.tab]?.isEmpty == false {
                DeskBackButton(name: backName) {
                    whereabouts.open[whereabouts.tab]?.removeLast()
                }
            } else if let back {
                back
            } else if let parentBot {
                DeskBackButton(name: inALine(parentBot)) { destination.does(.bot(parentBot)) }
            }
            if !title.isEmpty {
                Text(verbatim: title)
                    .type(.headline)
                    .foregroundStyle(Paint.text)
                    .lineLimit(1)
                    .accessibilityAddTraits(.isHeader)
            }
            beside
            Spacer(minLength: 0)
        }
        .padding(.horizontal, Space.xxl)
        .deskHeaderRow()
    }
}

extension Session {
    /// This moment, as this Mac's clock and calendar have it.
    var moment: Moment { Moment(clock.now(), calendar: clock.calendar) }
}

/// Like the phone's Back control, with the destination on hover.
struct DeskBackButton: View {
    let name: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: "chevron.backward")
                .font(.headline.weight(.semibold))
                .foregroundStyle(Paint.text)
                .frame(width: Desk.answer, height: Desk.answer)
                .modifier(ControlGlass(shape: Circle()))
                .lighterWhenOver(in: Circle())
                .clickable(in: Circle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: name))
        .accessibilityHint("Go back")
        .help(Text(verbatim: "Back to \(name)"))
        .keyboardShortcut("[")
    }
}

/// A button of a head: a symbol, as large as is easy to hit.
struct DeskButton: View {
    let symbol: Symbol
    let spoken: LocalizedStringKey
    let act: () -> Void

    var body: some View {
        Button(action: act) {
            symbol.drawn(Desk.icon)
                .foregroundStyle(Paint.muted)
                .frame(width: Desk.button, height: Desk.button)
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .hovered(wider: 0, taller: 0)
        .help(Text(spoken))
        .accessibilityLabel(Text(spoken))
    }
}

struct SidebarButton: View {
    @Environment(\.sidebar) private var sidebar
    @Environment(\.accessibilityReduceMotion) private var isStill

    var body: some View {
        DeskButton(symbol: .sidebar, spoken: "Show or hide the sidebar") {
            withAnimation(isStill ? nil : .default) { sidebar.wrappedValue.toggle() }
        }
        .keyboardShortcut("s", modifiers: [.command, .control])
    }
}

extension EnvironmentValues {
    /// Whether the sidebar shows.
    @Entry var sidebar = Binding.constant(true)
}
#endif
