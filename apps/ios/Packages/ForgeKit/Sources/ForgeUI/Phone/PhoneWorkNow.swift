import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

struct PhoneWorkNow: View {
    let store: FactoryStore
    let card: CardInfo
    let seen: Seen
    @State private var readings = Readings()

    private var run: RunSummary? {
        store.runs.value?.first { $0.number == card.run?.number }
    }

    var body: some View {
        let chat = store.chat(.card(card.number))
        let reply = chat.replies.last { $0.run == run?.number }
        let message = chat.messages.last { $0.authorKind == .known(.bot) && $0.runId == run?.id }
        let words = reply?.text ?? message?.text ?? run?.said
        let bot = reply?.bot ?? message?.author ?? run?.bot ?? PhoneProjectWork.bot(card)
        let failure = run?.status == .known(.failed) ? run?.error.map(flowing) : nil
        if run?.isActive == true || words != nil || failure != nil || card.waitsForYou {
            let writing = reply != nil && run?.isActive == true
            if let run, run.isActive {
                PhoneStopWork(store: store, run: run, section: "Now")
            } else {
                PhoneSection(name: card.waitsForYou ? "Now" : "Latest update")
            }
            VStack(alignment: .leading, spacing: Space.l) {
                if let words, !words.isEmpty {
                    let reading = readings.of("update", words, isWriting: writing)
                    let stamp = reply == nil ? message?.tsMs ?? run?.updatedAtMs : run?.updatedAtMs
                    update(bot, at: stamp, writing: writing) {
                        MarkdownPiece(
                            reading: reading, parts: reading.parts.indices,
                            cards: store.linkedCards(in: .card(card.number)), startsTight: true
                        )
                        .equatable()
                        .modifier(OpensCards())
                    }
                }
                if let failure, !failure.isEmpty {
                    update(run?.bot ?? bot, at: run?.updatedAtMs) {
                        HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                            Symbol.failed.drawn(Space.l).foregroundStyle(Paint.failed)
                                .accessibilityLabel("Failed")
                            Text(verbatim: failure).type(.body).foregroundStyle(Paint.text)
                        }
                    }
                } else if words?.isEmpty != false {
                    update(bot, at: run?.updatedAtMs) {
                        SecondLineView(line: PhoneProjectWork.second(card))
                    }
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if let ask = store.waitingAsks.first(where: { store.place(of: $0).card == card.number }) {
                Opening(place: .ask(ask.id), spoken: "Read and answer") {
                    Text("Read and answer").type(.subheadlineSemibold).foregroundStyle(Paint.text)
                        .frame(minHeight: Space.tap)
                }
            }
        }
    }

    private func update(
        _ bot: String?, at stamp: Int?, writing: Bool = false, @ViewBuilder content: () -> some View
    ) -> some View {
        VStack(alignment: .leading, spacing: Space.s) {
            if let bot {
                Who(name: inALine(bot), look: seen.looks[bot],
                    time: stamp.map { seen.moment.when($0) }, isWriting: writing)
            }
            content()
        }
    }
}
