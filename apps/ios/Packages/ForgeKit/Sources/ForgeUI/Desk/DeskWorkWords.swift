#if os(macOS)
import ForgeText
import ForgeWire

/// Plain words, shared wherever a piece of work is listed. No card numbers
/// or execution machinery escape into a work row.
struct DeskWorkWords {
    let bot: String?
    let under: String
    let mark: PixelMark?

    init(card: CardInfo, isNext: Bool = false) {
        if case .bot(let id) = card.assignee { bot = id } else { bot = nil }
        let who = bot.map(inALine) ?? "No bot yet"
        if card.waitsForYou {
            (under, mark) = ("needs you", .field)
        } else if isNext {
            (under, mark) = (who, nil)
        } else if card.state == .working {
            (under, mark) = ("\(who) is working on it", nil)
        } else if card.state?.mark == .failed || card.state?.mark == .stopped {
            (under, mark) = ("got stuck", .crack)
        } else if card.isDone {
            (under, mark) = ("finished", nil)
        } else {
            // A future state is not guessed into one the app knows.
            (under, mark) = (card.state?.word ?? who, nil)
        }
    }
}
#endif
