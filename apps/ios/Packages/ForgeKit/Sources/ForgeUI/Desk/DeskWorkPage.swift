#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The finished result or, while work is under way, what was asked and the
/// last thing a bot said. No duplicate facts, execution steps or card chat.
struct DeskWorkPage: View {
    let session: Session
    let store: FactoryStore
    let detail: CardDetail

    @State private var problem: String?
    @Environment(\.measures) private var measures

    private var card: CardInfo { detail.card }
    private var result: ResultInfo? {
        guard card.isDone else { return nil }
        return store.shelf.result(ofCard: card.number)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if result?.tainted == true { DeskOutside().padding(.bottom, Space.l) }
            if !card.isDone, let state = card.state {
                Text(verbatim: state.word)
                    .type(.subheadline).foregroundStyle(Paint.muted)
                    .padding(.bottom, Space.s)
            }
            DeskPageHead(title: result?.words ?? card.title) {
                DeskWorkMetadata(session: session, store: store, card: card, result: result)
            }
            if let warning = detail.titleWarning { WarningLine(words: warning) }
            if card.isDone {
                if let result {
                    if result.has(.after) {
                        DeskResultPictures(
                            store: store, result: result,
                            pictureWidth: (Desk.workPage - 2 * Space.margin - Space.l) / 2)
                    }
                    if !result.tried.isEmpty {
                        DeskWorkLabel(name: "What was tried")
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
                }
                if detail.request(showingResult: result != nil) != nil {
                    DeskWorkLabel(name: "What was asked")
                    asked
                }
            } else {
                now
                if detail.request(showingResult: false) != nil {
                    DeskWorkLabel(name: "What was asked")
                    asked
                }
            }
        }
        .padding(.top, Space.l)
    }

    @ContentBuilder private var asked: some View {
        if let text = detail.request(showingResult: result != nil) {
            WrittenBy(written: detail.written, looks: store.looks)
            MarkdownView(text: text, cards: store.linkedCards(in: .card(card.number)), style: .asked(by: detail.written.by, naming: Set(store.team.map(\.id))))
                .equatable()
                .modifier(OpensCards())
                .textSelection(.enabled)
        }
    }

    @ContentBuilder private var now: some View {
        let chat = store.chat(.card(card.number))
        let last = chat.messages.last { $0.authorKind == .known(.bot) }
        let live = chat.replies.last
        let bot = live?.bot ?? last?.author
        let words = live?.text ?? last?.text
        let active = store.runs(in: .card(card.number)).filter(\.isActive)
        DeskWorkLabel(name: !active.isEmpty || card.waitsForYou ? "Now" : "Latest update")
        if let words, !words.isEmpty {
            HStack(alignment: .top, spacing: Space.m) {
                FaceView(look: bot.flatMap { store.looks[$0] }, pixel: Pixel.row, works: !active.isEmpty)
                MarkdownView(text: words, cards: store.linkedCards(in: .card(card.number)), style: .desk)
                    .equatable()
                    .modifier(OpensCards())
                    .textSelection(.enabled)
            }
        } else {
            let state = DeskWorkWords(card: card)
            HStack(spacing: Space.m) {
                FaceView(look: state.bot.flatMap { store.looks[$0] }, pixel: Pixel.row)
                Text(verbatim: state.under).type(.body).foregroundStyle(Paint.muted)
            }
        }
        if let problem { FailureLine(words: flowing(problem)) }
        if !active.isEmpty {
            DeskStopWork(store: store, card: card) { problem = $0 }
            .padding(.top, Space.m)
            .padding(.leading, Space.lead + Space.m)
        }
    }

}
#endif
