import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The app: five places, each kept as it was left, with the tabs at the foot
/// of their first screens and the factory's menu over them
/// (docs/spec-ios.md §2).
public struct RootView: View {
    let session: Session
    /// None on the made-up factory, which nothing is paired with.
    let pairAgain: PairAgain?

    /// What a script asked to see first, as `StartsAt` reads it.
    let opening: StartsAt?

    @State private var whereabouts = Whereabouts()
    @State private var showsSettings = false
    /// The screen's width.
    @State private var wide: CGFloat = 0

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
        .sheet(isPresented: $showsSettings) { SettingsSheet(session: session) }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { wide = $0 }
        .environment(whereabouts)
        .environment(\.tabMarks, TabMarks(session.shown))
        .onChange(of: session.shown?.id, initial: true) { old, shown in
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
                    // The tab says where you are: the bar has the factory alone.
                    ToolbarItem(placement: .principal) { Color.clear.accessibilityHidden(true) }
                    ToolbarItem(placement: .navigation) {
                        FactoryMenu(
                            session: session, pairAgain: pairAgain,
                            most: BarRoom.mostFactory(wide: wide)
                        ) {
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
}

extension View {
    /// A pushed screen's bar, with the system's back button. It has no tabs:
    /// a chat's prompt and an ask's answers have the foot.
    fileprivate func pushed(_ place: Place, in session: Session) -> some View {
        let title = barTitle(place, factory: session.shownFactory?.name ?? "")
        return self
            // What the back button's own menu calls it.
            .navigationTitle(Text(verbatim: title ?? ""))
            .toolbarTitleDisplayMode(.inline)
            .toolbar {
                if let title, !place.hasItsOwnHead {
                    ToolbarItem(placement: .principal) { BarTitleView(title: title) }
                }
            }
            .hidesSystemTabs()
    }
}

extension Place {
    /// Whether the screen puts something of its own in the middle of the bar:
    /// a chat has the face of who answers there.
    var hasItsOwnHead: Bool {
        switch self {
        case .chat, .factorysChat, .card: true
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
            case .chats: ChatsScreen(session: session, store: store)
            case .waiting: WaitingScreen(session: session, store: store)
            case .results: ResultsScreen(session: session, store: store)
            case .activity: ActivityScreen(session: session, store: store, tab: tab)
            case .used: UsedScreen(session: session, store: store, tab: tab)
            }
        } else {
            BeforeFactories(session: session, tab: tab)
        }
    }
}

/// What a row opens.
struct PushedScreen: View {
    let session: Session
    let place: Place
    let tab: Tabs

    var body: some View {
        if let store = session.shown {
            switch place {
            #if os(macOS)
                case .projectResults(let name): DeskResults(session: session, store: store, project: name)
            #endif
            case .quiet: QuietScreen(session: session, store: store, tab: tab)
            case .project(let name):
                ProjectScreen(session: session, store: store, name: name, tab: tab)
            case .chat(let name): chat(.project(name), store)
            case .factorysChat: chat(.lead, store)
            case .card(let number): chat(.card(number), store)
            case .ask(let id): AskScreen(session: session, store: store, id: id, tab: tab)
            case .old(let bot): chat(.bot(bot), store)
            case .bot(let bot): BotScreen(session: session, store: store, bot: bot, tab: tab)
            case .message(let talk, let id):
                MessageScreen(
                    session: session, store: store, tab: tab, talk: talk,
                    text: store.longText(id, in: talk))
            case .asked(let card):
                MessageScreen(
                    session: session, store: store, tab: tab, talk: .card(card),
                    text: store.longText(ofCard: card))
            case .activity: ActivityScreen(session: session, store: store, tab: tab)
            case .used: UsedScreen(session: session, store: store, tab: tab)
            case .run(let number):
                RunScreen(session: session, store: store, number: number, tab: tab)
            case .runs: RunsScreen(session: session, store: store, tab: tab)
            case .routine(let name):
                RoutineScreen(session: session, store: store, name: name, tab: tab)
            case .routines: RoutinesScreen(session: session, store: store, tab: tab)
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
