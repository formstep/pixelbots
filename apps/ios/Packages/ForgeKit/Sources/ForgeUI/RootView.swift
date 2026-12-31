import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The app: three tabs, each with its own place, and the factory's menu over
/// them (docs/spec-ios.md §2).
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
        // dock on each screen has the tabs.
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
                .toolbarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .navigation) {
                        FactoryMenu(
                            session: session, pairAgain: pairAgain,
                            most: BarRoom.mostFactory(wide: wide)
                        ) {
                            whereabouts.push($0)
                        } openSettings: {
                            showsSettings = true
                        }
                    }
                }
                .hidesSystemTabs()
                .navigationDestination(for: Place.self) { place in
                    let title = barTitle(place, factory: session.shownFactory?.name ?? "")
                    PushedScreen(session: session, place: place, tab: tab)
                        // What the back button's own menu calls it.
                        .navigationTitle(Text(verbatim: title ?? ""))
                        .toolbarTitleDisplayMode(.inline)
                        .toolbar {
                            if let title {
                                ToolbarItem(placement: .principal) { BarTitleView(title: title) }
                            }
                        }
                        .hidesSystemTabs()
                }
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
            case .waiting: WaitingScreen(session: session, store: store)
            case .projects: ProjectsScreen(session: session, store: store)
            case .bots: BotsScreen(session: session, store: store)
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
            case .quiet: QuietScreen(session: session, store: store, tab: tab)
            case .project(let name):
                ProjectScreen(session: session, store: store, name: name, tab: tab)
            case .chat(let name): chat(.project(name), store)
            case .factorysChat: chat(.lead, store)
            case .card(let number): chat(.card(number), store)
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
        let hint = session.factories.value == nil ? Hint(.unknown, bots: nil) : nil
        Scrolling(session: session, tab: tab, hint: hint) {
            PageName(tab)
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
            }
            if let factory = session.shownFactory, let store = session.shown {
                SectionLabel(name: factory.name, isFirst: lock == nil)
                NavigationLink {
                    ModelsDestination(session: session, store: store, name: factory.name)
                } label: {
                    Row(hasLead: false) {} main: {
                        RowText(title: Text("Models"), second: SecondLine(.words("Default provider and model")))
                    } tail: {}
                }
                .buttonStyle(.plain)
                .hovered()
                .accessibilityLabel(Text("Models, default provider and model for this factory, button"))
            }
        }
    }
}
