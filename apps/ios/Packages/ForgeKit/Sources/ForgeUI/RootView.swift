import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

enum Tabs: String, CaseIterable {
    case chats = "Chats"
    case board = "Board"
    case factory = "Factory"

    /// Filled when it's the one in front.
    func symbol(isChosen: Bool) -> Symbol {
        switch self {
        case .chats: isChosen ? .chatsChosen : .chats
        case .board: isChosen ? .boardChosen : .board
        case .factory: isChosen ? .factoryChosen : .factory
        }
    }
}

/// The app: three tabs, each with its own place, and the bar's two controls
/// over them (docs/spec-ios.md §2).
public struct RootView: View {
    let session: Session

    @State private var whereabouts = Whereabouts()
    @State private var showsSettings = false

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
        .environment(whereabouts)
        .onChange(of: session.shown?.id, initial: true) { _, shown in whereabouts.show(shown) }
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
                        FactoryMenu(session: session) { showsSettings = true }
                    }
                    waiting
                }
                .hidesSystemTabs()
                .navigationDestination(for: Place.self) { place in
                    let title = session.shown.flatMap { BarTitle(place, in: $0) }
                    PushedScreen(session: session, place: place, tab: tab)
                        // What the back button's own menu calls it.
                        .navigationTitle(Text(verbatim: title?.words ?? ""))
                        .toolbarTitleDisplayMode(.inline)
                        .toolbar {
                            if let title {
                                ToolbarItem(placement: .principal) { BarTitleView(title: title) }
                            }
                            // It would open the chat it stands in.
                            if place != .lead { waiting }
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
            case .chats: ChatsScreen(session: session, store: store)
            case .board: BoardScreen(session: session, store: store)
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
        if place == .quiet, let store = session.shown {
            QuietScreen(session: session, store: store, tab: tab)
        } else {
            NotBuilt()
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
            PageName(tab: tab)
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

    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    if let reach = session.reach {
                        ReachLine(reach: reach, calendar: session.clock.calendar)
                    }
                    EmptyLine("This screen isn't built yet.")
                }
                .padding(.horizontal, Space.margin)
            }
            .navigationTitle("Settings")
            .toolbarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button {
                        dismiss()
                    } label: {
                        Symbol.failed.image
                    }
                    .accessibilityLabel("Close")
                }
            }
        }
        .presentationBackground(Paint.panel)
        .presentationDetents([.medium, .large])
        .presentationDragIndicator(.visible)
    }
}
