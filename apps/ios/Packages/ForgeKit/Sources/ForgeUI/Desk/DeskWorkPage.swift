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

    @State private var stopping = false
    @State private var problem: String?
    @Environment(\.measures) private var measures

    private var card: CardInfo { detail.card }
    private var result: ResultInfo? {
        guard card.isDone else { return nil }
        return store.shelf.results.value?.first { $0.card == card.number }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            DeskPageHead(title: result?.words ?? card.title) {
                Text(verbatim: result?.caption(at: session.moment) ?? metadata)
                    .type(.footnote).foregroundStyle(Paint.muted)
            }
            if let warning = detail.titleWarning { WarningLine(words: warning) }
            if card.isDone {
                if let result {
                    if result.tainted { DeskOutside() }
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
                DeskWorkLabel(name: "What was asked")
                asked
            } else {
                asked
                now
            }
        }
        .padding(.top, Space.xxl)
    }

    @ContentBuilder private var asked: some View {
        if let text = detail.asksFor {
            WrittenBy(written: detail.written, looks: store.looks)
            MarkdownView(text: text, style: .asked(by: detail.descriptionBy, naming: Set(store.team.map(\.id))))
                .equatable()
                .textSelection(.enabled)
        }
    }

    private var metadata: String {
        [card.project.map(inALine), session.moment.relativeDay(card.updatedAtMs)].compactMap(\.self)
            .joined(separator: " · ")
    }

    @ContentBuilder private var now: some View {
        let chat = store.chat(.card(card.number))
        let last = chat.messages.last { $0.authorKind == .known(.bot) }
        let live = chat.replies.last
        let bot = live?.bot ?? last?.author
        let words = live?.text ?? last?.text
        let active = store.runs(in: .card(card.number)).filter(\.isActive)
        DeskWorkLabel(name: "Now")
        if let words, !words.isEmpty {
            HStack(alignment: .top, spacing: Space.m) {
                FaceView(look: bot.flatMap { store.looks[$0] }, pixel: Pixel.row, works: !active.isEmpty)
                MarkdownView(text: words, style: .desk).equatable().textSelection(.enabled)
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
            Button { stop(active) } label: {
                HStack(spacing: Space.s) {
                    Symbol.stopped.drawn(beside: .body, measures).foregroundStyle(Paint.bad)
                    Text("Stop").type(.body).foregroundStyle(Paint.text)
                }
            }
            .buttonStyle(AnswerStyle(isQuiet: true))
            .disabled(stopping || !store.isConnected)
            .padding(.top, Space.m)
            .padding(.leading, Space.lead + Space.m)
        }
    }

    private func stop(_ runs: [RunSummary]) {
        stopping = true
        Task {
            for run in runs {
                if let why = await store.stop(run) { problem = why; break }
            }
            stopping = false
        }
    }
}
#endif
