#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The finished result or, while work is under way, what was asked and the
/// last thing a bot said. No duplicate facts, execution steps or card chat.
struct DeskWorkPage: View {
    let seen: Seen
    let store: FactoryStore
    let detail: CardDetail

    @Environment(\.measures) private var measures

    private var card: CardInfo { detail.card }
    private var result: ResultInfo? {
        guard card.isDone else { return nil }
        return store.shelf.result(ofCard: card.number)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            DeskPageHead(title: result?.words ?? card.title, card: card.number) {
                WorkMetadata(detail: detail, seen: seen, result: result)
                    .padding(.top, Space.xs)
            }
            if let result {
                if result.has(.after) {
                    DeskResultPictures(
                        store: store, result: result,
                        pictureWidth: (Desk.workPage - 2 * Space.margin - Space.l) / 2)
                }
                if !result.tried.isEmpty {
                    DeskWorkLabel(name: "What was tried", isFirst: !result.has(.after))
                    ForEach(result.tried.indices, id: \.self) { index in
                        let tried = result.tried[index]
                        HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                            (tried.worked ? Symbol.done : .failed).drawn(beside: .body, measures)
                                .foregroundStyle(tried.worked ? Paint.good : .failed)
                                .accessibilityLabel(Text(tried.worked ? "worked" : "didn't work"))
                            Text(verbatim: inALine(tried.words)).type(.body).foregroundStyle(Paint.text)
                        }
                        .padding(.bottom, Space.s)
                        .accessibilityElement(children: .combine)
                    }
                }
                if detail.request(showingResult: true) != nil {
                    DeskWorkLabel(name: "Details", isFirst: !result.has(.after) && result.tried.isEmpty)
                    asked
                }
            } else {
                WorkNow(store: store, card: card, seen: seen)
                if detail.request(showingResult: false) != nil {
                    DeskWorkLabel(name: "Details", isFirst: true)
                    asked
                }
            }
        }
        .padding(.top, Space.l)
    }

    @ContentBuilder private var asked: some View {
        if let text = detail.request(showingResult: result != nil) {
            WrittenBy(written: detail.written, looks: seen.looks, placement: .introduction)
            MarkdownView(text: text, cards: store.linkedCards(in: .card(card.number)), style: .asked(by: detail.written.by, naming: Set(store.team.map(\.id))))
                .equatable()
                .modifier(OpensCards())
                .textSelection(.enabled)
            WrittenBy(written: detail.written, looks: seen.looks, placement: .footer)
        }
    }
}
#endif
