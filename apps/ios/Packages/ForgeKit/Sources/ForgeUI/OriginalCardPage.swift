import ForgeStore
import ForgeText
import SwiftUI

/// The card behind a result or update. Its title and request always come
/// from card.show, even if the project has a newer result for this card.
struct OriginalCardPage: View {
    let session: Session
    let store: FactoryStore
    let number: Int
    let tab: Tabs

    @State private var readings = Readings()

    var body: some View {
        let read = store[card: number]
        let gone = store.isGone(.card(number))
        Page(
            session, store, tab, needs: [.bots, .projects, .boards, .card(number)],
            writer: gone ? nil : Writer(store, .about(.card(number))),
            problems: gone ? [] : [read.problem], isRead: gone || read.value != nil,
            hasPrompt: !gone && read.value != nil
        ) { seen in
            if !gone, let detail = read.value {
                PhoneWorkHead(detail: detail, seen: seen, original: true)
            }
        } content: { seen in
            if gone {
                EmptyLine("This work isn't here any more.")
            } else if let detail = read.value {
                if let words = detail.asksFor {
                    let reading = readings.of("original", words)
                    let cards = store.linkedCards(in: .card(number))
                    let style = MarkdownStyle.asked(by: detail.written.by, naming: Set(store.team.map(\.id)))
                    PhoneSection(name: "Details")
                    WrittenBy(written: detail.written, looks: seen.looks, placement: .introduction)
                    ForEach(reading.pieces, id: \.self) { parts in
                        MarkdownPiece(reading: reading, parts: parts, cards: cards, style: style).equatable()
                    }
                    WrittenBy(written: detail.written, looks: seen.looks, placement: .footer)
                }
            }
        }
        .modifier(OpensCards())
        .environment(\.pageInset, Phone.pageInset)
    }
}
