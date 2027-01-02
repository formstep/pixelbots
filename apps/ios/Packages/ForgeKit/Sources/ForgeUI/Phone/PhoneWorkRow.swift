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
        let inset = (Space.tap - Space.lead) / 2
        HStack(alignment: .top, spacing: Phone.workGap - inset) {
            Opening(place: place, spoken: spoken) {
                FaceView(look: bot.flatMap { seen.looks[$0] }, pixel: Pixel.row, isSquare: false)
                    .frame(width: Space.lead, height: Space.lead)
                    .padding(.top, Space.s + Space.xs)
                    .frame(width: Space.tap, height: Space.tap)
                    .contentShape(.rect)
            }
            .padding(.leading, -inset)
            .accessibilityHidden(true)
            HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                CardNumberLink(number: card.number, alignment: .trailing).type(.subheadline)
                Opening(place: place, spoken: spoken) {
                    PhoneWorkLine(title: inALine(card.title), second: second, look: nil, hasFace: false)
                }
            }
        }
    }
}
