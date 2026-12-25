import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The app: three tabs, each with its own place, and the bar's two controls
/// over them (docs/spec-ios.md §2).
public struct RootView: View {
    let session: Session

    @State private var whereabouts = Whereabouts()
    @State private var showsSettings = false
    /// The screen's width, and the width of the title on the lead's tab.
    @State private var wide: CGFloat = 0
    @State private var title: CGFloat = 0

    public init(session: Session) {
        self.session = session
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
        .background { measure }
        .environment(whereabouts)
        .environment(\.leadTab, LeadTab(session.shown))
        .onChange(of: session.shown?.id, initial: true) { _, shown in whereabouts.show(shown) }
        .onChange(of: session.reach) { _, reach in say(reach) }
        .task { session.start() }
    }

    /// The title as wide as it is by itself: in a bar it can't be measured,
    /// since one that doesn't fit isn't there.
    private var measure: some View {
        BarTitleView(title: BarTitle(.lead, in: session.shown) ?? .words(LeadTab.unknown))
            .fixedSize()
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { title = $0 }
            .hidden()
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
        let shown = BarTitle(tab, in: session.shown)
        let room = BarRoom(wide: wide, title: shown == nil ? nil : title)
        return NavigationStack(path: path) {
            FirstScreen(session: session, tab: tab)
                .toolbarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .navigation) {
                        FactoryMenu(session: session, most: room.mostFactory) { showsSettings = true }
                    }
                    if let shown {
                        ToolbarItem(placement: .principal) {
                            Narrowed(width: room.mostTitle) { BarTitleView(title: shown) }
                        }
                    }
                    // In the lead's chat it's for what's out of view.
                    if tab != .lead || !whereabouts.seesWaiting { waiting }
                }
                .hidesSystemTabs()
                .navigationDestination(for: Place.self) { place in
                    let title = BarTitle(place)
                    PushedScreen(session: session, place: place, tab: tab)
                        // What the back button's own menu calls it.
                        .navigationTitle(Text(verbatim: title?.words ?? ""))
                        .toolbarTitleDisplayMode(.inline)
                        .toolbar {
                            if let title {
                                ToolbarItem(placement: .principal) { BarTitleView(title: title) }
                            }
                            waiting
                        }
                        .hidesSystemTabs()
                }
        }
    }

    @ToolbarContentBuilder private var waiting: some ToolbarContent {
        if let count = session.shown?.waiting, count > 0 {
            ToolbarItem(placement: .primaryAction) {
                WaitingMark(count: count) { whereabouts.openLead() }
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
            case .lead: ChatScreen(session: session, store: store, talk: .lead, tab: tab)
            case .projects: ProjectsScreen(session: session, store: store)
            case .factory: FactoryScreen(session: session, store: store)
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
        switch (place, session.shown) {
        case (.quiet, let store?): QuietScreen(session: session, store: store, tab: tab)
        case (.project(let name), let store?):
            ProjectScreen(session: session, store: store, name: name, tab: tab)
        case (.chat(let name), let store?):
            ChatScreen(session: session, store: store, talk: .project(name), tab: tab)
        case (.card(let number), let store?):
            ChatScreen(session: session, store: store, talk: .card(number), tab: tab)
        case (.bot(let bot), let store?):
            BotScreen(session: session, store: store, bot: bot, tab: tab)
        case (.old(let bot), let store?):
            ChatScreen(session: session, store: store, talk: .bot(bot), tab: tab)
        case (.message(let talk, let id), let store?):
            MessageScreen(store: store, talk: talk, id: id)
        default: NotBuilt()
        }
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
            if tab != .lead { PageName(tab) }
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

private struct SettingsSheet: View {
    let session: Session

    var body: some View {
        Sheet(session: session, title: Text("Settings")) {
            EmptyLine("This screen isn't built yet.")
        }
    }
}
