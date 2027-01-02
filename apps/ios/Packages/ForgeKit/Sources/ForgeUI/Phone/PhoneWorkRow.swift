import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The work row used by a project and its complete Next list.
struct PhoneWorkRow: View {
    let card: CardInfo
    let seen: Seen

    var body: some View {
        let second = PhoneProjectWork.second(card)
        let bot = PhoneProjectWork.bot(card)
        let spoken = [bot, inALine(card.title), second.spoken].compactMap(\.self).joined(separator: ", ")
        let ask = seen.store.waitingAsks.first { seen.store.place(of: $0).card == card.number }
        let place = ask.map { Place.ask($0.id) } ?? .card(card.number)
        Opening(place: place, spoken: spoken) {
            PhoneWorkLine(
                title: inALine(card.title), second: second, look: bot.flatMap { seen.looks[$0] },
                number: card.number)
        }
        .opensInlineCard()
    }
}
