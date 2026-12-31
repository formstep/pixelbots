import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// Everything that waits for you, the oldest first: one row for each, which
/// opens it whole (docs/spec-ios.md §5.6). Nothing is answered from here.
struct WaitingScreen: View {
    let session: Session
    let store: FactoryStore

    @Environment(\.accessibilityReduceMotion) private var isStill

    var body: some View {
        let asks = store.waitingAsks
        Page(
            session, store, .waiting, needs: Need.ofAsks(in: store),
            problems: [store.asks.problem, store.bots.problem],
            isRead: store.asks.value != nil, hasPrompt: false
        ) { _ in
        } content: { seen in
            if asks.isEmpty {
                EmptyLine("Nothing waits for you.")
            }
            ForEach(asks, id: \.id) { ask in
                row(ask, seen)
            }
            .animation(isStill ? nil : Motion.fade, value: asks.map(\.id))
        }
        .watchesAnswers(of: store)
    }

    private func row(_ ask: ApprovalInfo, _ seen: Seen) -> some View {
        let place = store.place(of: ask)
        let page = AskPage(ask, place, store.leader, seen.moment)
        let time = seen.moment.brief(ask.createdAtMs)
        return WaitingRow(
            ask: ask.id, page: page, place: place.plain, look: page.bot.flatMap { seen.looks[$0] },
            time: time)
    }
}

/// One thing that waits: who asks, Forge's sentence of what, where it
/// belongs, and since when.
private struct WaitingRow: View {
    let ask: Int
    let page: AskPage
    /// Where it belongs, in plain words.
    let place: String?
    let look: Look?
    let time: String

    @Environment(\.measures) private var measures

    var body: some View {
        let spoken = [page.head.spoken, place, time].compactMap(\.self).joined(separator: ", ")
        Opening(place: .ask(ask), spoken: spoken) {
            HStack(alignment: .top, spacing: Space.m) {
                Plate(looks: page.bot == nil ? [] : [look], symbol: .asks)
                VStack(alignment: .leading, spacing: Space.xs / 2) {
                    HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                        Text.coded(page.head, measures, in: .headline)
                            .type(.headline)
                            .foregroundStyle(Paint.text)
                            .frame(maxWidth: .infinity, alignment: .leading)
                        Text(verbatim: time)
                            .type(.footnote)
                            .foregroundStyle(Paint.muted)
                            .fixedSize()
                    }
                    if let place {
                        Text(verbatim: held(place))
                            .type(.subheadline)
                            .foregroundStyle(Paint.muted)
                            .lineLimit(2)
                    }
                }
                .padding(.top, Space.xs)
            }
            .padding(.vertical, Space.s + Space.xs / 2)
            .contentShape(.rect)
        }
    }
}

/// One thing that waits for you, whole: everything its answer covers, and
/// the answers (docs/spec-ios.md §6). A row of Waiting and a card in a chat
/// open it; it's answered nowhere else.
struct AskScreen: View {
    let session: Session
    let store: FactoryStore
    let id: Int
    let tab: Tabs

    /// Whether it was there when the page came: one that's gone since was
    /// answered, here or on the Mac.
    @State private var wasThere = false
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let ask = store.asks.value?.first { $0.id == id }
        Page(
            session, store, tab, needs: Need.ofAsks(in: store),
            problems: [store.asks.problem, store.bots.problem],
            isRead: store.asks.value != nil, hasLead: false, hasPrompt: false
        ) { _ in
        } content: { seen in
            if let ask {
                let giving = Giving(ask, in: store)
                let page = AskPage(ask, store.place(of: ask), store.leader, seen.moment).on(giving.way)
                AskView(
                    page: page, look: page.bot.flatMap { seen.looks[$0] }, talk: store.talk(of: ask),
                    isOn: !seen.isAway, isAway: seen.isAway, giving: giving
                )
                .padding(.top, Space.s)
            } else {
                EmptyLine("This doesn't wait for you any more.")
            }
        }
        .watchesAnswers(of: store)
        .onChange(of: ask != nil, initial: true) { _, isThere in
            // Answered: back to where you came from.
            if isThere { wasThere = true } else if wasThere { dismiss() }
        }
    }
}

extension AskPlace {
    /// Where an ask belongs, on a row: its project and its card by its title,
    /// or its chat. The ask's own page has the number too.
    var plain: String? {
        let card = title.map(inALine) ?? card.map { "#\($0)" }
        guard let card else { return chat.map { $0.prefix(1).uppercased() + $0.dropFirst() } }
        return [project.map(inALine), card].compactMap(\.self).joined(separator: " · ")
    }
}

extension Need {
    /// What a page of asks reads: the asks, and what says where each belongs.
    @MainActor
    static func ofAsks(in store: FactoryStore) -> Set<Need> {
        store.busyBoards.union(Need.ofActivity).union([.bots, .projects, .asks, .boards])
    }
}

extension View {
    /// Follows what becomes of your answers while a page of asks is open.
    @MainActor
    func watchesAnswers(of store: FactoryStore) -> some View {
        onChange(of: store.waitingAsks) { old, new in
            store.answers.look(at: new, after: old, in: store)
        }
        .sensoryFeedback(.success, trigger: store.answers.taken)
        .sensoryFeedback(.error, trigger: store.answers.refused)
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
