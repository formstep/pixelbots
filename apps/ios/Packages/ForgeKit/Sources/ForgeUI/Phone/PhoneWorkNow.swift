import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

struct PhoneWorkNow: View {
    let store: FactoryStore
    let card: CardInfo
    let seen: Seen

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
            let showAuthor = writing || bot != PhoneProjectWork.bot(card)
            let time = reply == nil ? message.map { seen.moment.when($0.tsMs) } : nil
            PhoneSection(
                name: run?.isActive == true || card.waitsForYou ? "Now" : "Latest update",
                time: showAuthor ? nil : time)
            VStack(alignment: .leading, spacing: Space.s) {
                if showAuthor, let bot {
                    Who(name: inALine(bot), look: seen.looks[bot],
                        time: time, isWriting: writing)
                }
                if let words, !words.isEmpty {
                    MarkdownView(text: words, cards: store.linkedCards(in: .card(card.number)))
                        .equatable()
                        .modifier(OpensCards())
                } else if failure?.isEmpty != false {
                    SecondLineView(line: PhoneProjectWork.second(card))
                }
                if let failure, !failure.isEmpty {
                    HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                        Symbol.failed.drawn(Space.l).foregroundStyle(Paint.failed)
                            .accessibilityLabel("Failed")
                        Text(verbatim: failure).type(.body).foregroundStyle(Paint.text)
                    }
                }
                if let run, run.isActive { PhoneStopWork(store: store, run: run) }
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
}
