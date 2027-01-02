import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// One text whole, that's too long for its chat.
struct MessageScreen: View {
    @Environment(\.isDesk) private var isDesk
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

    private var writer: Writer {
        if case .card(let number) = talk { Writer(store, .about(.card(number))) } else { Writer(store) }
    }

    /// What its words would be about.
    private var card: Int? { if case .card(let number) = talk { number } else { nil } }

    /// A card's chat is only read from here: what waits to be sent there
    /// goes when you say so.
    private var needs: Set<Need> {
        guard let card else { return [.bots, .chat(talk)] }
        return [.bots, .boards, .card(card), .history(talk)]
    }

    private var hint: Hint? {
        if let card, store.isGone(.card(card)) { return nil }
        guard let hint = Hint(store.leader, bots: store.bots.value) else { return nil }
        if case .card = talk { return .aboutThis }
        if case .lead(let lead) = hint { return .message(lead) }
        return hint
    }

    var body: some View {
        Scrolling(session: session, tab: tab, hint: hint, writer: writer) {
            if let text = text ?? last {
                let reading = readings.of("whole", text.words)
                let bots = Set((store.bots.value ?? []).map(\.id))
                let style = text.style(naming: bots)
                // As in its chat, a card's number opens, but in no bubble.
                let cards = text.isInBubble ? [] : store.linkedCards(in: talk)
                LazyVStack(alignment: .leading, spacing: 0) {
                    if let written = text.written {
                        if let card, let detail = store[card: card].value {
                            InlineCardTitle(title: inALine(detail.card.title), number: card)
                                .type(.title2).foregroundStyle(Paint.text)
                                .accessibilityAddTraits(.isHeader)
                                .opensInlineCard()
                                .padding(.bottom, Space.l)
                        }
                        WrittenBy(written: written, looks: store.looks, placement: isDesk ? .above : .introduction)
                    }
                    ForEach(reading.pieces, id: \.self) { parts in
                        MarkdownPiece(reading: reading, parts: parts, cards: cards, style: style)
                            .equatable()
                    }
                    if !isDesk, let written = text.written {
                        WrittenBy(written: written, looks: store.looks, placement: .footer)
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
        .modifier(OpensCards())
        .modifier(KeptUp(store: store, needs: needs))
        .onChange(of: text, initial: true) { if let text { last = text } }
    }
}

/// A text that's too long for its chat.
struct LongText: Equatable {
    /// Where it's from. It looks as it does there.
    enum Origin: Equatable {
        case message(isYours: Bool)
        /// What a card asks for.
        case card(Written)
    }

    let words: String
    let from: Origin

    fileprivate var written: Written? {
        if case .card(let written) = from { written } else { nil }
    }

    fileprivate var isInBubble: Bool { from == .message(isYours: true) }

    fileprivate func style(naming bots: Set<String>) -> MarkdownStyle {
        switch from {
        case .message(isYours: true): .yours(naming: bots, hasMenu: false)
        case .message(isYours: false): .read
        case .card(let written): .asked(by: written.by, naming: bots)
        }
    }
}

extension FactoryStore {
    /// A message by its id. One of yours may not be the Mac's yet.
    func longText(_ id: String, in talk: Talk) -> LongText? {
        let chat = chat(talk)
        if let message = chat.messages.first(where: { $0.id == id }) {
            return LongText(
                words: message.text, from: .message(isYours: message.authorKind == .known(.you)))
        }
        return chat.outgoing.first { $0.id.uuidString == id }
            .map { LongText(words: $0.text, from: .message(isYours: true)) }
    }

    /// What a card asks for.
    func longText(ofCard number: Int) -> LongText? {
        guard let card = self[card: number].value, let words = card.asksFor else { return nil }
        return LongText(words: words, from: .card(card.written))
    }
}
