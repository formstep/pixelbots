import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The app: Chat, Projects and Bots, each kept as it was left, with its own
/// tabs and the menu at the top right
/// (docs/spec-ios.md §2).
public struct RootView: View {
    let session: Session
    /// None on the made-up factory, which nothing is paired with.
    let pairAgain: PairAgain?

    /// What a script asked to see first, as `StartsAt` reads it.
    let opening: StartsAt?

    @State private var whereabouts = Whereabouts()
    @State private var showsSettings = false
    @State private var showsUsage = false

    /// `opening` is what shows first, for a script that takes pictures.
    public init(session: Session, opening: String? = nil) {
        self.init(session: session, pairAgain: nil, opening: opening.flatMap(StartsAt.init))
    }

    init(session: Session, pairAgain: PairAgain?, opening: StartsAt? = nil) {
        (self.session, self.pairAgain, self.opening) = (session, pairAgain, opening)
    }

    public var body: some View {
        // It keeps each tab as it was left. Its own bar never shows: the
        // tabs are drawn at the foot of each first screen (`PhoneTabs`).
        let tab = Binding(get: { whereabouts.tab }, set: { whereabouts.tap($0) })
        TabView(selection: tab) {
            ForEach(Tabs.allCases, id: \.self) { tab in
                Tab(value: tab) { stack(tab) }
            }
        }
        .monospacedDigit()
        .tint(Paint.text)
        .sheet(isPresented: $showsUsage) {
            if let store = session.shown {
                PhoneUsageSheet(session: session, store: store, tab: whereabouts.tab)
                    .id(store.id)
            }
        }
        .sheet(isPresented: $showsSettings) { SettingsSheet(session: session) }
        .environment(whereabouts)
        .environment(\.factoryWorkSession, session)
        .environment(\.tabMarks, TabMarks(session.shown))
        .onChange(of: session.shown?.id, initial: true) { old, shown in
            if old != shown { showsUsage = false }
            whereabouts.show(shown)
            if old == nil, shown != nil, let opening {
                whereabouts.start(at: opening)
                showsSettings = opening.isSettings
            }
        }
        .onChange(of: session.reach) { _, reach in say(reach) }
        .task { session.start() }
    }

    /// The reach line is read when it comes.
    private func say(_ reach: Reach?) {
        guard let reach else { return }
        let words = [reach.head, reach.words(in: session.clock.calendar)]
        AccessibilityNotification.Announcement(words.joined(separator: ". ")).post()
    }

    private func stack(_ tab: Tabs) -> some View {
        let path = Binding(
            get: { whereabouts.open[tab] ?? [] }, set: { whereabouts.open[tab] = $0 })
        return NavigationStack(path: path) {
            FirstScreen(session: session, tab: tab)
                // Not for what's pushed: that inherits from the stack.
                .environment(\.hasTabs, true)
                .hidesSystemTabs()
                .navigationTitle(Text(tab.name))
                .toolbarTitleDisplayMode(.inline)
                .toolbar {
                    if tab != .chats {
                        #if os(iOS)
                            // Its whole width and no glass: what doesn't fit
                            // the system's button becomes "…".
                            ToolbarItem(placement: .topBarLeading) {
                                name(of: tab).fixedSize()
                            }
                            .sharedBackgroundVisibility(.hidden)
                        #else
                            ToolbarItem(placement: .navigation) {
                                name(of: tab)
                            }
                        #endif
                    }
                    ToolbarItem(placement: .principal) { Color.clear.accessibilityHidden(true) }
                    ToolbarItem(placement: .primaryAction) {
                        PhoneMenu(session: session, pairAgain: pairAgain, usage: { showsUsage = true }) {
                            showsSettings = true
                        }
                    }
                }
                .navigationDestination(for: Place.self) { place in
                    PushedScreen(session: session, place: place, tab: tab)
                        .pushed(place, in: session)
                }
        }
    }

    private func name(of tab: Tabs) -> some View {
        Text(tab.name).type(.title3).foregroundStyle(Paint.text)
            .padding(.leading, Phone.pageInset - Space.l)
            .accessibilityAddTraits(.isHeader)
    }
}

extension View {
    /// A pushed screen's bar, with the system's back button. Its current
    /// tab stays lit; sheets, pictures and the keyboard hide the tabs.
    fileprivate func pushed(_ place: Place, in session: Session) -> some View {
        let title = phoneBarTitle(place, store: session.shown, factory: session.shownFactory?.name ?? "")
        return self
            // What the back button's own menu calls it.
            .navigationTitle(Text(verbatim: title ?? ""))
            .toolbarTitleDisplayMode(.inline)
            .toolbar {
                if let title, !place.hasItsOwnHead {
                    ToolbarItem(placement: .principal) { BarTitleView(title: title) }
                } else if place.saysItsNameOnThePage {
                    // Or the system writes the name here a second time.
                    ToolbarItem(placement: .principal) { Color.clear.accessibilityHidden(true) }
                }
            }
            .hidesSystemTabs()
            .environment(\.hasTabs, place.keepsPhoneTabs)
    }
}

extension Place {
    /// The legacy ask pages keep their original room and controls until
    /// #328 replaces them. Work and reading pages retain the current tab.
    var keepsPhoneTabs: Bool {
        switch self {
        case .ask, .questions: false
        default: true
        }
    }

    /// Whether the screen puts something of its own in the middle of the bar:
    /// a chat has the name of who answers there.
    var hasItsOwnHead: Bool {
        switch self {
        case .chat, .factorysChat, .card, .originalCard, .project, .next, .ask, .questions: true
        default: false
        }
    }
}

extension Place {
    /// Whether the page begins with its own name.
    fileprivate var saysItsNameOnThePage: Bool {
        switch self {
        case .card, .originalCard, .project, .factorysChat, .ask, .questions: true
        default: false
        }
    }
}

/// What a tab shows before anything is opened on it.
struct FirstScreen: View {
    let session: Session
    let tab: Tabs

    var body: some View {
        if let store = session.shown {
            switch tab {
            case .chats:
                ChatScreen(session: session, store: store, talk: .lead)
                    .environment(\.isLeadHome, true)
            case .projects: PhoneProjects(session: session, store: store)
            case .bots: PhoneBots(session: session, store: store)
            }
        } else {
            BeforeFactories(session: session, tab: tab)
        }
    }
}

/// What a row opens.
struct PushedScreen: View {
    @Environment(Whereabouts.self) private var whereabouts
    let session: Session
    let place: Place
    let tab: Tabs

    var body: some View {
        if let store = session.shown {
            switch place {
            #if os(macOS)
            case .file, .document, .botDetail:
                DeskPushed(session: session, store: store, place: place)
            #endif
            case .projectResults(let name):
                #if os(macOS)
                    DeskResults(session: session, store: store, project: name)
                #else
                    ResultsScreen(session: session, store: store, project: name, tab: tab)
                #endif
            case .quiet: QuietScreen(session: session, store: store, tab: tab)
            case .project(let name):
                PhoneProject(session: session, store: store, name: name, tab: tab)
            case .next(let name):
                PhoneProjectNext(session: session, store: store, name: name, tab: tab)
            case .chat(let name):
                PhoneProject(session: session, store: store, name: name, tab: tab)
            case .factorysChat: chat(.lead, store)
            case .conversation(let talk): chat(talk, store)
            case .card(let number):
                PhoneWork(session: session, store: store, number: number, tab: tab)
            case .originalCard(let number):
                OriginalCardPage(session: session, store: store, number: number, tab: tab)
            case .ask, .questions:
                ChatScreen(session: session, store: store, talk: .lead)
                    .onAppear {
                        if case .ask(let id) = place { whereabouts.showQuestion(id) }
                        else { whereabouts.showQuestion(nil) }
                    }
            case .old(let bot), .bot(let bot):
                PhoneBots(session: session, store: store, tab: tab, bot: bot)
            case .message(let talk, let id):
                MessageScreen(
                    session: session, store: store, tab: tab, talk: talk,
                    text: store.longText(id, in: talk))
            case .asked(let card):
                MessageScreen(
                    session: session, store: store, tab: tab, talk: .card(card),
                    text: store.longText(ofCard: card))
            case .activity: PhoneBots(session: session, store: store)
            case .used: UsedScreen(session: session, store: store, tab: tab)
            case .run(let number):
                if let card = store.runs.value?.first(where: { $0.number == number })?.card {
                    PhoneWork(session: session, store: store, number: card, tab: tab)
                } else {
                    PhoneBots(session: session, store: store, tab: tab)
                }
            case .runs: PhoneBots(session: session, store: store, tab: tab)
            case .routine, .routines: RoutinesScreen(session: session, store: store, tab: tab)
            }
        } else {
            NotBuilt()
        }
    }

    private func chat(_ talk: Talk, _ store: FactoryStore) -> some View {
        ChatScreen(session: session, store: store, talk: talk)
    }
}

/// What a tab shows until the Mac first says which factories it has.
private struct BeforeFactories: View {
    let session: Session
    let tab: Tabs

    var body: some View {
        // Once it's known that there's no factory, nobody would get it.
        let hint: Hint? = nil
        Scrolling(session: session, tab: tab, hint: hint) {
            if let problem = session.factories.problem {
                FailureLine(words: flowing(problem)) { session.retry([]) }
            } else if session.factories.value != nil {
                EmptyLine(
                    "No factory yet. Run \(Text("forge").monospaced()) on your Mac to make one."
                )
            } else if session.reach == nil {
                Skeleton()
            }
        }
        .refreshable { await session.pull([]) }
    }
}

/// Stands for each screen a later milestone builds. Each brings its own
/// prompt.
private struct NotBuilt: View {
    var body: some View {
        ScrollView {
            EmptyLine("This screen isn't built yet.")
                .padding(.horizontal, Space.margin)
        }
        .docked(nil)
        .background(Paint.canvas)
    }
}

struct SettingsSheet: View {
    let session: Session

    @Environment(\.appLock) private var lock

    var body: some View {
        Sheet(session: session, title: Text("Settings")) {
            if let lock {
                SectionLabel(name: "This phone", isFirst: true)
                LockSwitch(lock: lock)
            } else {
                EmptyLine("Nothing to set here. A factory's settings are on your Mac.")
            }
        }
    }
}
