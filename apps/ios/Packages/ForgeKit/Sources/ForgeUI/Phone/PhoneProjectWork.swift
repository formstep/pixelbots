import ForgeText
import ForgeWire

/// A board read through the existing allowed method, presented as work, not
/// columns. Waiting work never disappears into Next or the finished results.
struct PhoneProjectWork {
    let now: [CardInfo]
    let next: [CardInfo]

    init(_ board: BoardInfo) {
        let cards = BoardList(board).columns.flatMap(\.cards)
        now = cards.filter {
            $0.waitsForYou || ![.known(.backlog), .known(.ready), .known(.done)].contains($0.shownIn.actsAs)
        }
        next = cards.filter {
            !$0.waitsForYou && [.known(.backlog), .known(.ready)].contains($0.shownIn.actsAs)
        }
    }

    static func bot(_ card: CardInfo) -> String? {
        if let bot = card.run?.bot { return bot }
        if case .bot(let bot) = card.assignee { return bot }
        return nil
    }

    static func standing(_ card: CardInfo) -> Standing? {
        if let state = card.state { return state }
        // Compact rows omit waits-for-cards and needs-a-bot. A labeled
        // status must not claim that a blocked card is ready.
        if let explicit = card.standing { return .of(explicit) }
        if card.shownIn.actsAs == .known(.done) { return .done }
        if card.run?.status == .known(.failed) { return .failed }
        return nil
    }

    static func second(_ card: CardInfo) -> SecondLine {
        if card.waitsForYou { return SecondLine(.status(.asksYou)) }
        switch card.standing {
        case .known(.failed), .known(.notStarting), .known(.stopped), .known(.interrupted):
            var state = Standing.failed
            state.word = "got stuck"
            return SecondLine(.status(state))
        case .known(.working):
            let who = card.run?.bot ?? bot(card)
            var working = Standing.working
            working.word = who.map { "\(inALine($0)) is working" } ?? "Working"
            return SecondLine(.status(working))
        default:
            if let state = standing(card) { return SecondLine(.status(state)) }
            return SecondLine(.words(bot(card).map(inALine) ?? "No bot yet"))
        }
    }
}
