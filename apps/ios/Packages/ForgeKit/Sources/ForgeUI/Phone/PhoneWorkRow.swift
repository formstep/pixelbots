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
        if let ask = seen.store.waitingAsks.first(where: { seen.store.place(of: $0).card == card.number }) {
            HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                row(.ask(ask.id), second, fillsWidth: false)
                CardNumberLink(number: card.number).type(.subheadline)
                Spacer(minLength: 0)
            }
        } else {
            row(.card(card.number), numbered(second))
        }
    }

    private func numbered(_ status: SecondLine) -> SecondLine {
        var line = status
        line.parts.append(.card(card.number))
        return line
    }

    private func row(_ place: Place, _ second: SecondLine, fillsWidth: Bool = true) -> some View {
        let bot = PhoneProjectWork.bot(card)
        let spoken = [bot, inALine(card.title), second.spoken].compactMap(\.self).joined(separator: ", ")
        return Opening(place: place, spoken: spoken) {
            PhoneWorkLine(title: inALine(card.title), second: second, look: bot.flatMap { seen.looks[$0] }, fillsWidth: fillsWidth)
        }
    }
}
