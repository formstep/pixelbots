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

    @Environment(\.isDesk) private var isDesk
    @State private var readings = Readings()

    var body: some View {
        let read = store[card: number]
        let gone = store.isGone(.card(number))
        Page(
            session, store, tab, needs: [.bots, .boards, .card(number)],
            writer: gone ? nil : Writer(store, .about(.card(number))),
            problems: gone ? [] : [read.problem], isRead: gone || read.value != nil,
            hasPrompt: !gone && read.value != nil
        ) { seen in
            if !gone, let detail = read.value {
                if isDesk {
                    let card = detail.card
                    VStack(alignment: .leading, spacing: Space.s) {
                        CardHead(card: card, then: [], looks: seen.looks, showsDependencies: false)
                        let name = inALine(card.shownIn.name)
                        let column = card.state.map { $0.word.lowercased() != name.lowercased() } == true ? "Column: \(name)" : nil
                        let facts = [card.project.map(inALine), column, "\(inALine(card.priority.text)) priority"]
                        Text(verbatim: facts.compactMap(\.self).joined(separator: " · "))
                            .type(.subheadline).foregroundStyle(Paint.muted)
                    }
                } else {
                    PhoneWorkHead(detail: detail, seen: seen, original: true)
                }
            }
        } content: { seen in
            if gone {
                EmptyLine("This work isn't here any more.")
            } else if let detail = read.value {
                related("Waits for", detail.card.waitsFor ?? [])
                if let words = detail.asksFor {
                    let reading = readings.of("original", words)
                    let cards = store.linkedCards(in: .card(number))
                    let style = MarkdownStyle.asked(by: detail.written.by, naming: Set(store.team.map(\.id)))
                    PhoneSection(name: isDesk ? "What was asked" : "Details")
                    WrittenBy(written: detail.written, looks: seen.looks, placement: isDesk ? .above : .introduction)
                    ForEach(reading.pieces, id: \.self) { parts in
                        MarkdownPiece(reading: reading, parts: parts, cards: cards, style: style).equatable()
                    }
                    if !isDesk {
                        WrittenBy(written: detail.written, looks: seen.looks, placement: .footer)
                    }
                }
            }
        }
        .modifier(OpensCards())
        .environment(\.pageInset, Phone.pageInset)
    }

    @ViewBuilder private func related(_ label: LocalizedStringKey, _ cards: [Int]) -> some View {
        if !cards.isEmpty {
            HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                Text(label).foregroundStyle(Paint.muted)
                Flowing {
                    ForEach(cards, id: \.self) { card in
                        CardNumberLink(number: card)
                    }
                }
            }
            .type(.subheadline)
            .padding(.top, Space.s)
        }
    }
}
