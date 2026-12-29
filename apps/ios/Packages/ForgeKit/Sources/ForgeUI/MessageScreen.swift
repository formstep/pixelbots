import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// One text whole, that's too long for its chat.
struct MessageScreen: View {
    let store: FactoryStore
    /// None once it isn't there any more.
    let text: LongText?

    /// What it was last: one of yours is another message once the Mac has
    /// it, and what you're reading stays.
    @State private var last: LongText?
    @State private var readings = Readings()

    var body: some View {
        ScrollView {
            if let text = text ?? last {
                let reading = readings.of("whole", text.words)
                let bots = Set((store.bots.value ?? []).map(\.id))
                let style = text.isYours ? .yours(naming: bots, hasMenu: false) : MarkdownStyle.read
                LazyVStack(alignment: .leading, spacing: 0) {
                    ForEach(reading.pieces, id: \.self) { parts in
                        MarkdownPiece(reading: reading, parts: parts, style: style).equatable()
                    }
                }
                .padding(.vertical, text.isYours ? Fixed.bubbleWords : 0)
                .padding(.horizontal, text.isYours ? Space.l : 0)
                .background {
                    if text.isYours {
                        RoundedRectangle(cornerRadius: Corner.bubble).fill(Paint.panel)
                    }
                }
                .padding(.horizontal, Space.margin)
                .padding(.vertical, Space.s)
            }
        }
        .onChange(of: text, initial: true) { if let text { last = text } }
        .docked(nil)
        .background(Paint.canvas)
    }
}

/// A text that's too long for its chat.
struct LongText: Equatable {
    let words: String
    /// Whether you wrote it. It looks as it does in its chat.
    let isYours: Bool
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
        guard let card = self[card: number].value, let words = card.card.description else {
            return nil
        }
        let isYours = if case .you = card.descriptionBy { true } else { false }
        return LongText(words: words, isYours: isYours)
    }
}
