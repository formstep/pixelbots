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
    /// Whether the list's rows have a lead.
    let hasLead: Bool
    /// Off where the page has fields of its own.
    let hasPrompt: Bool
    /// What the screen shows beside its needs, read again with them when the
    /// list is pulled down or what failed is tried again.
    let alsoReads: (@MainActor () async -> Void)?
    /// Set while the prompt stands on the keyboard.
    @Binding var isWriting: Bool
    /// Set while the list is scrolled to its end, where a screen asks for it.
    let isAtEnd: Binding<Bool>?
    /// What stands over a failure: the page's name, or a project's head.
    @ViewBuilder let name: (Seen) -> Name
    @ViewBuilder let content: (Seen) -> Content

    @Environment(\.isDesk) private var isDesk

    /// Whether the first load takes long enough to be seen: the skeleton
    /// shows from then on, and a bot's face looks.
    @State private var isLate = false

    init(
        _ session: Session, _ store: FactoryStore, _ tab: Tabs, needs: Set<Need>,
        writer: Writer? = nil, problems: [String?], isRead: Bool, hasLead: Bool = true,
        hasPrompt: Bool = true,
        alsoReads: (@MainActor () async -> Void)? = nil,
        isWriting: Binding<Bool> = .constant(false), isAtEnd: Binding<Bool>? = nil,
        @ViewBuilder name: @escaping (Seen) -> Name,
        @ViewBuilder content: @escaping (Seen) -> Content
    ) {
        (self.session, self.store, self.tab, self.needs) = (session, store, tab, needs)
        self.writer = writer ?? Writer(store)
        problem = problems.compactMap(\.self).first.map(flowing)
        self.isRead = isRead
        self.hasLead = hasLead
        self.hasPrompt = hasPrompt
        self.alsoReads = alsoReads
        _isWriting = isWriting
        self.isAtEnd = isAtEnd
        self.name = name
        self.content = content
    }

    var body: some View {
        let isLoading = !isRead && problem == nil && session.reach == nil
        TimelineView(.periodic(from: .now, by: KeptUp.tick)) { _ in
            let seen = Seen(store, at: moment, isAway: session.reach != nil)
            Scrolling(
                session: session, tab: tab, hint: hint, writer: writer, isWriting: $isWriting,
                isAtEnd: isAtEnd
            ) {
                name(seen)
                if let problem {
                    FailureLine(words: problem) {
                        session.retry(needs)
                        if let alsoReads { Task { await alsoReads() } }
                    }
                }
                if isRead {
                    content(seen)
                } else if isLoading {
                    SkeletonRows(hasLead: hasLead, isShown: isLate)
                }
            }
            .animation(Motion.fade, value: isRead)
        }
        .late($isLate, while: isLoading)
        .refreshable { await session.pull(needs, alsoReads: alsoReads) }
        .modifier(KeptUp(store: store, needs: needs))
    }

    private var hint: Hint? {
        guard hasPrompt else { return nil }
        let hint = Hint(store.leader, bots: store.bots.value)
        if hint != nil, let bot = writer.bot.map(inALine) {
            return writer.about.map { .about(bot, card: $0) } ?? .bot(bot)
        }
        if hint != nil, case .about(let subject) = writer.target {
            switch subject {
            case .card: return .aboutThis
            case .project(let name): return .aboutProject(inALine(name))
            }
        }
        if !isDesk, case .lead(let lead) = hint { return .message(lead) }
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
    var isAtEnd: Binding<Bool>?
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
    @Environment(\.isDesk) private var isDesk
    @Environment(\.pageInset) private var inset

    var body: some View {
        // At the accessibility sizes the reach line would take half the
        // screen, so there it scrolls with the list.
        let isPinned = !size.isAccessibilitySize
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                if !isPinned { reach }
                content
            }
            .padding(.horizontal, inset)
            .padding(.bottom, Space.xxl)
        }
        .scrollPosition($position)
        .scrollDismissesKeyboard(.immediately)
        // A phone has the system's soft blur where the list passes under the
        // bar, the prompt and the tabs. The Mac app ends it in the canvas.
        .scrollEdgeEffectHidden(isDesk, for: [.top, .bottom])
        .scrollEdgeEffectStyle(.soft, for: [.top, .bottom])
        // Told only of what this screen uses: with each more it's told of, a
        // draft in the prompt keeps the height of another text size more often.
        .onScrollGeometryChange(for: Stands.self) { [asks = isAtEnd != nil] in
            Stands(faded: $0.faded, isAtEnd: asks && $0.isScrolledToEnd)
        } action: { _, now in
            faded = now.faded
            if let isAtEnd, isAtEnd.wrappedValue != now.isAtEnd { isAtEnd.wrappedValue = now.isAtEnd }
        }
        .modifier(ListHead(faded: faded, head: $head, top: $top) {
            if isPinned, !isDesk, session.reach != nil {
                reach.pinned().padding(.horizontal, inset)
            }
        })
        .environment(\.listTop, top)
        .environment(\.isMacAway, session.reach != nil)
        .modifier(DockedList(hint: hint, writer: writer, head: head, isWriting: isWriting))
        .background(Paint.canvas)
        .animation(isStill ? nil : Motion.fade, value: session.reach == nil)
        .onChange(of: whereabouts.toTop[tab]) {
            withAnimation(isStill ? nil : .default) { position.scrollTo(edge: .top) }
        }
    }

    /// Where the list stands, as far as anything is drawn by it.
    private struct Stands: Equatable {
        let faded: CGFloat
        let isAtEnd: Bool
    }

    @ViewBuilder private var reach: some View {
        // The Mac app says it once, in the page's head.
        if !isDesk, let reach = session.reach {
            ReachLine(reach: reach, calendar: session.clock.calendar)
        }
    }
}

/// What stands over a list, under the bar. On a phone the list runs behind
/// it; the Mac app ends the list in the canvas there.
private struct ListHead<Head: View>: ViewModifier {
    /// How much of the Mac app's fade there is.
    let faded: CGFloat
    @Binding var head: CGFloat
    /// Where the list comes out from under it, on the screen.
    @Binding var top: CGFloat
    @ViewBuilder let content: Head

    @Environment(\.isDesk) private var isDesk

    func body(content list: Content) -> some View {
        if isDesk {
            list.safeAreaInset(edge: .top, spacing: 0) { measured(TopEdge(faded: faded) { content }) }
        } else {
            list.barred(.top) {
                measured(
                    VStack(spacing: 0) {
                        content
                        // Always there, so that where the list begins is known.
                        Color.clear.frame(height: 0)
                    }
                    .frame(maxWidth: .infinity))
            }
        }
    }

    private func measured(_ head: some View) -> some View {
        head
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { self.head = $0 }
            .onGeometryChange(for: CGFloat.self) { $0.frame(in: .global).maxY } action: { top = $0 }
    }
}

/// The dock under a list: on a phone where the list has a prompt, or the
/// tabs as a tab's first screen. A pushed list with neither runs to the
/// screen's foot.
private struct DockedList: ViewModifier {
    let hint: Hint?
    let writer: Writer?
    let head: CGFloat
    let isWriting: Binding<Bool>

    @Environment(\.isDesk) private var isDesk
    @Environment(\.hasTabs) private var hasTabs

    func body(content: Content) -> some View {
        if isDesk || hint != nil || hasTabs {
            content.docked(hint, writer, under: head, isWriting: isWriting)
        } else {
            content
        }
    }
}

extension EnvironmentValues {
    /// Where a list comes out from under the bar, on the screen.
    @Entry var listTop: CGFloat = 0
    /// New phone pages use their drawn margin without changing asks or Mac pages.
    @Entry var pageInset: CGFloat = Space.margin
}

/// A row that opens a screen: one button, whole.
struct Opening<Label: View>: View {
    let place: Place?
    /// What VoiceOver reads of it.
    let spoken: String
    /// How much taller than itself its ground is under the pointer: not at
    /// all where rows touch each other.
    var taller: CGFloat = 0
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
            .hovered(taller: taller)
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

extension Text {
    static func cardNumber(_ number: Int) -> Text {
        Text(verbatim: "#\(number)").underline()
    }
}

/// An independent action alongside a result, file or question.
struct CardNumberLink: View {
    let number: Int
    var caption: String? = nil
    var alignment: Alignment = .center
    /// Space from the surrounding margin that counts toward the tap target.
    var leadingInset: CGFloat = 0

    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.isDesk) private var isDesk

    var body: some View {
        let minimum: CGFloat? = isDesk ? nil : Space.tap
        Button { whereabouts.push(.originalCard(number)) } label: {
            let link = Text.cardNumber(number).foregroundStyle(Paint.text)
            let suffix = Text(verbatim: caption.map { " · \($0)" } ?? "").foregroundStyle(Paint.muted)
            Text("\(link)\(suffix)")
                .multilineTextAlignment(.leading)
                .fixedSize(horizontal: caption == nil, vertical: true)
                .padding(.leading, leadingInset)
                .frame(minWidth: minimum, minHeight: minimum, alignment: alignment)
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: "Open card #\(number)"))
        .accessibilityValue(Text(verbatim: caption ?? ""))
    }
}
