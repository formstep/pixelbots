import ForgeStore
import ForgeText
import SwiftUI

/// A list on a tab: under the bar the reach line, then the page's name or
/// head, what went wrong, and the rows. It says what it needs when it comes
/// and each minute it stays, and draws its times anew as they pass.
struct Page<Name: View, Content: View>: View {
    let session: Session
    let store: FactoryStore
    let tab: Tabs
    let needs: Set<Need>
    /// Where the prompt's words go.
    let writer: Writer
    /// What forged said of the first read that failed.
    let problem: String?
    /// Whether the list can be drawn. Until then rows without words stand
    /// for it, unless something says why there's none.
    let isRead: Bool
    /// Set while the prompt stands on the keyboard.
    @Binding var isWriting: Bool
    /// Set while the list is scrolled to its end.
    @Binding var isAtEnd: Bool
    /// What stands over a failure: the page's name, or a project's head.
    @ViewBuilder let name: (Seen) -> Name
    @ViewBuilder let content: (Seen) -> Content

    init(
        _ session: Session, _ store: FactoryStore, _ tab: Tabs, needs: Set<Need>,
        writer: Writer? = nil, problems: [String?], isRead: Bool,
        isWriting: Binding<Bool> = .constant(false), isAtEnd: Binding<Bool> = .constant(false),
        @ViewBuilder name: @escaping (Seen) -> Name,
        @ViewBuilder content: @escaping (Seen) -> Content
    ) {
        (self.session, self.store, self.tab, self.needs) = (session, store, tab, needs)
        self.writer = writer ?? Writer(store)
        problem = problems.compactMap(\.self).first.map(flowing)
        self.isRead = isRead
        _isWriting = isWriting
        _isAtEnd = isAtEnd
        self.name = name
        self.content = content
    }

    var body: some View {
        TimelineView(.periodic(from: .now, by: KeptUp.tick)) { _ in
            let seen = Seen(store, at: moment, isAway: session.reach != nil)
            Scrolling(
                session: session, tab: tab, hint: hint, writer: writer, isWriting: $isWriting,
                isAtEnd: $isAtEnd
            ) {
                name(seen)
                if let problem {
                    FailureLine(words: problem) { session.retry(needs) }
                }
                if isRead {
                    content(seen)
                } else if problem == nil, session.reach == nil {
                    Skeleton()
                }
            }
            .animation(Motion.fade, value: isRead)
        }
        .refreshable { await session.pull(needs) }
        .modifier(KeptUp(store: store, needs: needs))
    }

    private var hint: Hint? {
        let hint = Hint(store.leader, bots: store.bots.value)
        if hint != nil, let bot = writer.bot.map(inALine) {
            return writer.about.map { .about(bot, card: $0) } ?? .bot(bot)
        }
        if hint != nil, case .project(let name) = writer.talk { return .project(inALine(name)) }
        return hint
    }

    private var moment: Moment {
        Moment(session.clock.now(), calendar: session.clock.calendar)
    }
}

/// Says what a screen needs when it comes and each minute it stays.
struct KeptUp: ViewModifier {
    let store: FactoryStore
    let needs: Set<Need>

    private static let minute: Duration = .seconds(60)
    /// Often enough that "2 min" isn't late by much.
    static let tick: TimeInterval = 10

    private struct Asks: Hashable {
        let factory: String
        let needs: Set<Need>
    }

    func body(content: Content) -> some View {
        content.task(id: Asks(factory: store.id, needs: needs)) {
            while !Task.isCancelled {
                store.show(needs)
                try? await Task.sleep(for: Self.minute)
            }
        }
    }
}

/// What scrolls on a list's screen, between the bar and the dock, with
/// the reach line over it.
struct Scrolling<Content: View>: View {
    let session: Session
    let tab: Tabs
    /// None where there's no prompt.
    let hint: Hint?
    var writer: Writer?
    var isWriting: Binding<Bool> = .constant(false)
    var isAtEnd: Binding<Bool> = .constant(false)
    @ViewBuilder let content: Content

    @State private var position = ScrollPosition()
    /// How much of the list's top the reach line takes.
    @State private var head: CGFloat = 0
    /// Where the list comes out from under the bar, on the screen.
    @State private var top: CGFloat = 0
    /// How much of the fade under the bar there is.
    @State private var faded: CGFloat = 0

    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.dynamicTypeSize) private var size
    @Environment(\.accessibilityReduceMotion) private var isStill

    var body: some View {
        // At the accessibility sizes the reach line would take half the
        // screen, so there it scrolls with the list.
        let isPinned = !size.isAccessibilitySize
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                if !isPinned { reach }
                content
            }
            .padding(.horizontal, Space.margin)
            .padding(.bottom, Space.xxl)
        }
        .scrollPosition($position)
        .scrollDismissesKeyboard(.immediately)
        .scrollEdgeEffectHidden(true, for: [.top, .bottom])
        // All of it in one: of several changes in a frame SwiftUI drops some,
        // and a value of its own that then stays the same is never told again.
        .onScrollGeometryChange(for: ScrollGeometry.self) { $0 } action: { stands($1) }
        .safeAreaInset(edge: .top, spacing: 0) {
            TopEdge(faded: faded) {
                if isPinned { reach.padding(.horizontal, Space.margin) }
            }
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { head = $0 }
            .onGeometryChange(for: CGFloat.self) { $0.frame(in: .global).maxY } action: { top = $0 }
        }
        .environment(\.listTop, top)
        .docked(hint, writer, under: head, isWriting: isWriting)
        .background(Paint.canvas)
        .animation(isStill ? nil : Motion.fade, value: session.reach == nil)
        .onChange(of: whereabouts.toTop[tab]) {
            withAnimation(isStill ? nil : .default) { position.scrollTo(edge: .top) }
        }
    }

    /// Told at each step of a scroll, so it writes only what's new.
    private func stands(_ now: ScrollGeometry) {
        if faded != now.faded { faded = now.faded }
        if isAtEnd.wrappedValue != now.isScrolledToEnd { isAtEnd.wrappedValue = now.isScrolledToEnd }
    }

    @ViewBuilder private var reach: some View {
        if let reach = session.reach {
            ReachLine(reach: reach, calendar: session.clock.calendar)
        }
    }
}

extension EnvironmentValues {
    /// Where a list comes out from under the bar, on the screen.
    @Entry var listTop: CGFloat = 0
}

/// A row that opens a screen: one button, whole.
struct Opening<Label: View>: View {
    let place: Place?
    /// What VoiceOver reads of it.
    let spoken: String
    @ViewBuilder let label: Label

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        if let place {
            Button {
                whereabouts.push(place)
            } label: {
                label
            }
            .buttonStyle(.plain)
            // The button is the one element: another round it would be met
            // as a second.
            .accessibilityLabel(Text(verbatim: spoken))
        } else {
            label
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(Text(verbatim: spoken))
        }
    }
}
