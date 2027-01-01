import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

extension AskPlace {
    var plain: String? {
        let card = title.map(inALine) ?? card.map { "#\($0)" }
        guard let card else { return chat.map { $0.prefix(1).uppercased() + $0.dropFirst() } }
        return [project.map(inALine), card].compactMap(\.self).joined(separator: " · ")
    }
}

extension Need {
    /// The shared question tray reads the same facts as the original asks.
    @MainActor static func ofAsks(in store: FactoryStore) -> Set<Need> {
        store.busyBoards.union(Need.ofActivity).union([.bots, .projects, .asks, .boards])
    }
}

extension View {
    @MainActor func watchesAnswers(of store: FactoryStore) -> some View {
        onChange(of: store.waitingAsks) { old, new in
            store.answers.look(at: new, after: old, in: store)
        }
        .sensoryFeedback(.success, trigger: store.answers.taken)
        .sensoryFeedback(.error, trigger: store.answers.refused)
    }
}

struct Asker: Hashable {
    var bot: String
    var card: Int?
    var isItsOwn = false
    var state = Writing.Card.open
}

extension FactoryStore {
    var waitingAsks: [ApprovalInfo] {
        (asks.value ?? []).sorted { ($0.createdAtMs, $0.id) < ($1.createdAtMs, $1.id) }
    }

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
        guard let card = card(of: ask) else { return AskPlace(chat: ask.channel.map(leader.chat)) }
        let project = boards.value?.first { $0.numbers.contains(card) }?.project
        return AskPlace(card: card, title: title(ofCard: card), project: project)
    }

    func talk(of ask: ApprovalInfo) -> Talk? {
        card(of: ask).map(Talk.card) ?? ask.channel.map { Talk(place: $0, leader) }
    }

    func asker(of ask: ApprovalInfo) -> Asker? {
        let card = card(of: ask)
        guard bots.value?.contains(where: { $0.id == ask.requestedBy }) == true else { return nil }
        guard case .done(let done) = ask.ask else {
            return Asker(bot: ask.requestedBy, card: card,
                         isItsOwn: cards(for: ask.requestedBy).contains { $0.number == card })
        }
        return Asker(bot: done.worksOn ?? ask.requestedBy, card: card, isItsOwn: done.worksOn != nil,
                     state: done.didntComeIn ? .missed : .finished)
    }
}
