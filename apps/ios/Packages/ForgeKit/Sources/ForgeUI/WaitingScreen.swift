import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// Everything that waits for you, each ask whole and the oldest first
/// (docs/spec-ios.md §5.6).
struct WaitingScreen: View {
    let session: Session
    let store: FactoryStore

    /// The asks whose answers are past the bar.
    @State private var passed: Set<Int> = []
    @State private var isAtEnd = false
    @State private var isWriting = false
    /// Whom the prompt writes to since you tapped it, until it's sent or put
    /// away without a word.
    @State private var held: Asker?
    /// How often an ask went. The next one moves up then, so for a moment no
    /// tap answers.
    @State private var went = 0
    @State private var isResting = false

    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.isDesk) private var isDesk
    @Environment(\.accessibilityReduceMotion) private var isStill

    private static let rest: Duration = .seconds(2)

    var body: some View {
        let asks = store.waitingAsks
        let ids = asks.map(\.id)
        Page(
            session, store, .waiting,
            needs: store.busyBoards.union(Need.ofActivity).union([.bots, .projects, .asks, .boards]),
            writer: Writer(store, (held ?? top).map(Writer.Target.ask) ?? .page()),
            problems: [store.asks.problem, store.bots.problem],
            isRead: store.asks.value != nil, hasPrompt: !isDesk, isWriting: $isWriting, isAtEnd: $isAtEnd
        ) { _ in
            PageName(.waiting)
        } content: { seen in
            if asks.isEmpty {
                EmptyLine("Nothing waits for you.")
            }
            if isDesk {
                beside(asks, seen)
            } else {
                VStack(spacing: Space.m) {
                    ForEach(asks, id: \.id) { ask in
                        panel(ask, seen)
                    }
                }
                .animation(isStill ? nil : Motion.fade, value: ids)
            }
        }
        .onChange(of: ids) { old, new in
            guard !Set(old).isSubset(of: new) else { return }
            isResting = true
            went += 1
        }
        .task(id: went) {
            guard isResting else { return }
            try? await Task.sleep(for: Self.rest)
            if !Task.isCancelled { isResting = false }
        }
        .onChange(of: Holds(isWriting: isWriting, hasWords: hasWords), initial: true) { _, now in
            held = now.isWriting || now.hasWords ? held ?? top : nil
        }
    }

    private struct Holds: Equatable {
        let isWriting: Bool
        let hasWords: Bool
    }

    private var hasWords: Bool { !whereabouts.draft.isEmpty }

    /// Who asks at the top of the screen, or last once you've scrolled to the
    /// end: that one can't come up to the bar. None for Forge's own ask.
    private var top: Asker? {
        let asks = store.waitingAsks
        if isDesk { return shown(of: asks).flatMap(store.asker) }
        let ask = isAtEnd ? asks.last : asks.first { !passed.contains($0.id) }
        return ask.flatMap(store.asker)
    }

    private func shown(of asks: [ApprovalInfo]) -> ApprovalInfo? {
        // The oldest until you choose one.
        asks.first { $0.id == whereabouts.ask } ?? asks.first
    }

    /// The asks in a line or two each, and the chosen one whole.
    @ViewBuilder
    private func beside(_ asks: [ApprovalInfo], _ seen: Seen) -> some View {
        if let shown = shown(of: asks) {
            HStack(alignment: .top, spacing: Space.xxl) {
                VStack(spacing: Space.xs) {
                    ForEach(asks, id: \.id) { ask in
                        let page = AskPage(ask, store.place(of: ask), store.leader, seen.moment)
                        AskRow(
                            page: page, look: page.bot.flatMap { seen.looks[$0] },
                            isChosen: ask.id == shown.id
                        ) { whereabouts.ask = ask.id }
                    }
                }
                .frame(width: Desk.asks)
                #if os(macOS)
                    DeskAsk(info: shown, store: store, seen: seen).id(shown.id)
                #endif
            }
            .animation(isStill ? nil : Motion.fade, value: shown.id)
        }
    }

    private func panel(_ ask: ApprovalInfo, _ seen: Seen) -> some View {
        let page = AskPage(ask, store.place(of: ask), store.leader, seen.moment)
        return AskView(
            page: page, look: page.bot.flatMap { seen.looks[$0] }, talk: store.talk(of: ask),
            isOn: !isWriting && !isResting && !seen.isAway, canSend: session.canSend
        )
        .padding(.vertical, Space.l)
        .padding(.horizontal, Space.m)
        .background(Paint.panel, in: .rect(cornerRadius: Corner.bubble))
        .padding(.horizontal, -Space.m)
        .transition(.opacity)
        .modifier(PastTheBar { isPast in
            if isPast { passed.insert(ask.id) } else { passed.remove(ask.id) }
        })
    }
}

/// An ask in the list of them: whose, what, and where.
private struct AskRow: View {
    let page: AskPage
    let look: Look?
    let isChosen: Bool
    let choose: () -> Void

    @Environment(\.measures) private var measures

    var body: some View {
        Button(action: choose) {
            HStack(alignment: .top, spacing: Space.m) {
                Group {
                    if page.bot == nil {
                        LeadSymbol(symbol: .asks, paint: .accentFill)
                    } else {
                        FaceView(look: look, pixel: Pixel.tab)
                    }
                }
                .frame(width: Desk.tile)
                VStack(alignment: .leading, spacing: Space.xs) {
                    Text.coded(page.head, measures, in: .subheadlineSemibold)
                        .type(.subheadlineSemibold)
                        .foregroundStyle(Paint.text)
                    if let place = page.place {
                        Text(verbatim: place)
                            .type(.footnote)
                            .foregroundStyle(Paint.muted)
                    }
                }
                .multilineTextAlignment(.leading)
                Spacer(minLength: 0)
            }
            .padding(.vertical, Space.xs)
        }
        .buttonStyle(DeskRowStyle(isChosen: isChosen))
        .accessibilityAddTraits(isChosen ? .isSelected : [])
    }
}

/// Tells whether a thing's end is over what stands at the top of the list.
private struct PastTheBar: ViewModifier {
    let tell: (Bool) -> Void

    @Environment(\.listTop) private var top

    func body(content: Content) -> some View {
        content
            .onGeometryChange(for: Bool.self) { [top] in
                $0.frame(in: .global).maxY - Space.l <= top
            } action: {
                tell($0)
            }
    }
}

/// The bot that asks, and the card it asks on.
struct Asker: Hashable {
    var bot: String
    var card: Int?
    /// Whether the card is that bot's.
    var isItsOwn = false
    /// Whether what you write says that the card isn't done.
    var state = Writing.Card.open
}

extension FactoryStore {
    /// The oldest first, so that a new one moves nothing you're reading.
    var waitingAsks: [ApprovalInfo] {
        (asks.value ?? []).sorted { ($0.createdAtMs, $0.id) < ($1.createdAtMs, $1.id) }
    }

    /// The card an ask arose on.
    func card(of ask: ApprovalInfo) -> Int? {
        switch ask.ask {
        case .done(let done): return done.card
        case .gate(let gate): if let card = gate.card { return card }
        default: break
        }
        if case .card(let card)? = ask.channel.map({ Talk(place: $0, leader) }) { return card }
        return ask.run.flatMap { number in runs.value?.first { $0.number == number }?.card }
    }

    func place(of ask: ApprovalInfo) -> AskPlace {
        guard let card = card(of: ask) else {
            return AskPlace(chat: ask.channel.map(leader.chat))
        }
        let project = boards.value?.first { $0.numbers.contains(card) }?.project
        return AskPlace(card: card, title: title(ofCard: card), project: project)
    }

    /// The chat it arose in. None where a phone has none to show.
    func talk(of ask: ApprovalInfo) -> Talk? {
        card(of: ask).map(Talk.card) ?? ask.channel.map { Talk(place: $0, leader) }
    }

    func asker(of ask: ApprovalInfo) -> Asker? {
        let card = card(of: ask)
        guard bots.value?.contains(where: { $0.id == ask.requestedBy }) == true else { return nil }
        guard case .done(let done) = ask.ask else {
            return Asker(
                bot: ask.requestedBy, card: card,
                isItsOwn: cards(for: ask.requestedBy).contains { $0.number == card })
        }
        return Asker(
            bot: done.worksOn ?? ask.requestedBy, card: card, isItsOwn: done.worksOn != nil,
            state: done.didntComeIn ? .missed : .finished)
    }
}
