import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The original request, with its author and a route to the whole long text.
struct PhoneWorkText: View {
    let detail: CardDetail
    let words: String
    let store: FactoryStore
    let seen: Seen

    @State private var readings = Readings()
    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        let reading = readings.of("request", words, most: 12_000)
        VStack(alignment: .leading, spacing: 0) {
            WrittenBy(written: detail.written, looks: seen.looks, placement: .introduction)
            MarkdownPiece(
                reading: reading, parts: 0..<reading.parts.count,
                cards: store.linkedCards(in: .card(detail.card.number)),
                style: .asked(by: detail.written.by, naming: Set(store.team.map(\.id)))
            )
            .equatable()
            .modifier(OpensCards())
            WrittenBy(written: detail.written, looks: seen.looks, placement: .footer)
            if let count = reading.cutFrom {
                ShowAllCharacters(count: count) { whereabouts.push(.asked(card: detail.card.number)) }
            }
        }
    }
}
