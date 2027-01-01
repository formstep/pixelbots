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
        let failure = run?.status == .known(.failed) ? run?.error.map(flowing) : nil
        if run?.isActive == true || words != nil || failure != nil || card.waitsForYou {
            PhoneSection(name: "Now")
            HStack(alignment: .top, spacing: Phone.workGap) {
                FaceView(look: PhoneProjectWork.bot(card).flatMap { seen.looks[$0] }, pixel: Pixel.row, isSquare: false)
                    .frame(width: Space.lead, height: Space.lead)
                VStack(alignment: .leading, spacing: Space.s) {
                    if let warning = run?.outsideWarning { WarningLine(words: warning) }
                    if let words, !words.isEmpty {
                        MarkdownView(text: words).equatable()
                    } else {
                        SecondLineView(line: PhoneProjectWork.second(card))
                    }
                    if let failure, !failure.isEmpty { FailureLine(words: failure) }
                    if let run, run.isActive { PhoneStopWork(store: store, run: run) }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            if let ask = store.waitingAsks.first(where: { store.place(of: $0).card == card.number }) {
                Opening(place: .ask(ask.id), spoken: "Read and answer") {
                    Text("Read and answer").type(.subheadlineSemibold).foregroundStyle(Paint.text)
                        .frame(minHeight: Space.tap)
                }
            }
        }
    }
}
