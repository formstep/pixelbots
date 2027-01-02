import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// The two clients share the update selection and attribution. Mac Stop
/// covers all active runs on the card, even if a different one wrote last.
struct WorkNow: View {
    @Environment(\.isDesk) private var isDesk
    @State private var problem: String?
    let store: FactoryStore
    let card: CardInfo
    let seen: Seen
    @State private var readings = Readings()

    private var run: RunSummary? {
        store.runs.value?.first { $0.number == card.run?.number }
    }

    var body: some View {
        let chat = store.chat(.card(card.number))
        let active = isDesk && store.runs(in: .card(card.number)).contains(where: \.isActive)
        let reply = chat.replies.last { $0.run == card.run?.number }
        let message = chat.messages.last {
            guard $0.authorKind == .known(.bot) else { return false }
            // Older cards outlive the bounded run list. The card history
            // still carries its own author and timestamp.
            return run == nil || $0.runId == run?.id
        }
        let words = reply?.text ?? message?.text ?? run?.said
        let bot = reply?.bot ?? message?.author ?? run?.bot ?? PhoneProjectWork.bot(card)
        let failure = run?.status == .known(.failed) ? run?.error.map(flowing) : nil
        if active || run?.isActive == true || words?.isEmpty == false || failure?.isEmpty == false || card.waitsForYou {
            let writing = reply != nil && run?.isActive == true
            heading(active: active)
            VStack(alignment: .leading, spacing: Space.l) {
                if let words, !words.isEmpty {
                    let stamp = reply == nil ? message?.tsMs ?? run?.updatedAtMs : run?.updatedAtMs
                    WorkUpdate(bot: bot, stamp: stamp, seen: seen, writing: writing) {
                        update(words, writing: writing)
                    }
                }
                if let failure, !failure.isEmpty {
                    WorkUpdate(bot: run?.bot ?? bot, stamp: run?.updatedAtMs, seen: seen) {
                        HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                            Symbol.failed.drawn(Space.l).foregroundStyle(Paint.failed)
                                .accessibilityLabel("Failed")
                            Text(verbatim: failure).type(.body).foregroundStyle(Paint.text)
                        }
                    }
                } else if words?.isEmpty != false {
                    WorkUpdate(bot: bot, stamp: run?.updatedAtMs, seen: seen) {
                        SecondLineView(line: PhoneProjectWork.second(card))
                    }
                }
                if let problem { FailureLine(words: flowing(problem)) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.bottom, isDesk ? Space.xxl : 0)
            if !isDesk, let ask = store.waitingAsks.first(where: { store.place(of: $0).card == card.number }) {
                Opening(place: .ask(ask.id), spoken: "Read and answer") {
                    Text("Read and answer").type(.subheadlineSemibold).foregroundStyle(Paint.text)
                        .frame(minHeight: Space.tap)
                }
            }
        }
    }

    @ViewBuilder private func heading(active: Bool) -> some View {
        if isDesk {
            #if os(macOS)
            HStack(alignment: .firstTextBaseline) {
                DeskWorkLabel(name: active || card.waitsForYou ? "Now" : "Latest update", isFirst: true)
                if active {
                    Spacer()
                    DeskStopWork(store: store, card: card) { problem = $0 }
                }
            }
            #endif
        } else if let run, run.isActive {
            PhoneStopWork(store: store, run: run, section: "Now")
        } else {
            PhoneSection(name: card.waitsForYou ? "Now" : "Latest update")
        }
    }

    @ViewBuilder private func update(_ words: String, writing: Bool) -> some View {
        let cards = store.linkedCards(in: .card(card.number))
        #if os(macOS)
        if isDesk {
            MarkdownView(text: words, cards: cards, style: .desk)
                .equatable()
                .modifier(OpensCards())
                .textSelection(.enabled)
        } else {
            phoneUpdate(words, cards: cards, writing: writing)
        }
        #else
        phoneUpdate(words, cards: cards, writing: writing)
        #endif
    }

    private func phoneUpdate(_ words: String, cards: Set<Int>, writing: Bool) -> some View {
        let reading = readings.of("update", words, isWriting: writing)
        return MarkdownPiece(reading: reading, parts: reading.parts.indices, cards: cards, startsTight: true)
            .equatable()
            .modifier(OpensCards())
    }
}

private struct WorkUpdate<Content: View>: View {
    let bot: String?
    let stamp: Int?
    let seen: Seen
    var writing = false
    @ViewBuilder let content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s) {
            if let bot {
                Who(name: inALine(bot), look: seen.looks[bot],
                    time: stamp.map { seen.moment.when($0) }, isWriting: writing)
            }
            content
        }
    }
}
