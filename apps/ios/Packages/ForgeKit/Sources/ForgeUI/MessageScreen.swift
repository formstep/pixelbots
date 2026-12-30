import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// One text whole, that's too long for its chat.
struct MessageScreen: View {
    let session: Session
    let store: FactoryStore
    let tab: Tabs
    /// The chat it's from.
    let talk: Talk
    /// None once it isn't there any more.
    let text: LongText?

    /// What it was last: one of yours is another message once the Mac has
    /// it, and what you're reading stays.
    @State private var last: LongText?
    @State private var readings = Readings()

    var body: some View {
        Scrolling(session: session, tab: tab, hint: nil) {
            if let text = text ?? last {
                let reading = readings.of("whole", text.words)
                let bots = Set((store.bots.value ?? []).map(\.id))
                let style = text.style(naming: bots)
                // As in its chat, a card's number opens, but in no bubble.
                let cards = text.isInBubble ? [] : store.cardNumbers
                LazyVStack(alignment: .leading, spacing: 0) {
                    if let written = text.written {
                        WrittenBy(written: written, looks: store.looks)
                    }
                    ForEach(reading.pieces, id: \.self) { parts in
                        MarkdownPiece(reading: reading, parts: parts, cards: cards, style: style)
                            .equatable()
                    }
                }
                .padding(.vertical, text.isInBubble ? Fixed.bubbleWords : 0)
                .padding(.horizontal, text.isInBubble ? Space.l : 0)
                .background {
                    if text.isInBubble {
                        RoundedRectangle(cornerRadius: Corner.bubble).fill(Paint.panel)
                    }
                }
                .padding(.top, Space.s)
            }
        }
        .modifier(OpensCards(talk: talk))
        .onChange(of: text, initial: true) { if let text { last = text } }
    }
}

/// A text that's too long for its chat.
struct LongText: Equatable {
    let words: String
    /// Whether you wrote it. It looks as it does in its chat.
    let isYours: Bool
    /// Who wrote it, where it's a card's text and no message.
    var written: Written?

    fileprivate var isInBubble: Bool { isYours && written == nil }

    fileprivate func style(naming bots: Set<String>) -> MarkdownStyle {
        if let written { return .asked(by: written.by, naming: bots) }
        return isYours ? .yours(naming: bots, hasMenu: false) : .read
    }
}

extension FactoryStore {
    /// A message by its id. One of yours may not be the Mac's yet.
    func longText(_ id: String, in talk: Talk) -> LongText? {
        let chat = chat(talk)
        if let message = chat.messages.first(where: { $0.id == id }) {
            return LongText(words: message.text, isYours: message.authorKind == .known(.you))
        }
        return chat.outgoing.first { $0.id.uuidString == id }
            .map { LongText(words: $0.text, isYours: true) }
    }

    /// What a card asks for.
    func longText(ofCard number: Int) -> LongText? {
        guard let card = self[card: number].value, let words = card.asksFor else { return nil }
        let written = card.written
        return LongText(words: words, isYours: written.by == .you, written: written)
    }
}
