import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The work row used by a project and its complete Next list.
struct PhoneWorkRow: View {
    let card: CardInfo
    let seen: Seen

    private var place: Place {
        // The current ask pages stay intact until #328 supplies the shared tray.
        if let ask = seen.store.waitingAsks.first(where: { seen.store.place(of: $0).card == card.number }) {
            return .ask(ask.id)
        }
        return .card(card.number)
    }

    var body: some View {
        let second = PhoneProjectWork.second(card)
        Opening(place: place, spoken: [PhoneProjectWork.bot(card), inALine(card.title), second.spoken].compactMap(\.self).joined(separator: ", ")) {
            PhoneWorkLine(
                title: inALine(card.title), second: second,
                look: PhoneProjectWork.bot(card).flatMap { seen.looks[$0] })
        }
    }
}
