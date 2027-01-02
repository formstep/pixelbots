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
            PhoneSection(name: run?.isActive == true || card.waitsForYou ? "Now" : "Latest update")
            VStack(alignment: .leading, spacing: Space.s) {
                if let bot {
                    Who(name: inALine(bot), look: seen.looks[bot],
                        time: reply == nil ? message.map { seen.moment.when($0.tsMs) } : nil,
                        isWriting: reply != nil && run?.isActive == true)
                }
                if let warning = run?.outsideWarning { WarningLine(words: warning) }
                if let words, !words.isEmpty {
                    MarkdownView(text: words, cards: store.linkedCards(in: .card(card.number)))
                        .equatable()
                        .modifier(OpensCards())
                } else {
                    SecondLineView(line: PhoneProjectWork.second(card))
                }
                if let failure, !failure.isEmpty { FailureLine(words: failure) }
                if let run, run.isActive { PhoneStopWork(store: store, run: run) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(Space.l)
            .background(Paint.panel, in: .rect(cornerRadius: Corner.field))
            if let ask = store.waitingAsks.first(where: { store.place(of: $0).card == card.number }) {
                Opening(place: .ask(ask.id), spoken: "Read and answer") {
                    Text("Read and answer").type(.subheadlineSemibold).foregroundStyle(Paint.text)
                        .frame(minHeight: Space.tap)
                }
            }
        }
    }
}
