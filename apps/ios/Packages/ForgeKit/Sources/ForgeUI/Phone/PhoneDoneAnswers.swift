import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// Yes uses the established signed phone answer. Not yet begins a message
/// in the one Chat; it is never an unsigned denial of a Done ask.
struct PhoneDoneAnswers: View {
    let done: Ask.Done
    let page: AskPage
    let store: FactoryStore
    let giving: Giving
    let isOn: Bool
    let isAway: Bool

    @Environment(Whereabouts.self) private var whereabouts

    private var signedPage: AskPage {
        var page = page
        page.answers = .signed("Yes, done", "Not yet")
        page.onMac = nil
        return page.on(giving.way)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            if done.takesYes, !done.didntComeIn {
                if giving.way == .all, signedPage.onMac == nil {
                    AnswerButton(words: "Yes, done", isSigned: true, isGoing: giving.standing.going == .once) {
                        giving.give(.once)
                    }
                    .disabled(!isOn || !giving.standing.takesAnswers || !giving.allows(.button))
                } else if let why = signedPage.onMac {
                    OnMacView(onMac: why)
                } else {
                    Text(AskPage.cantYet).type(.footnote).foregroundStyle(Paint.muted)
                }
            } else if let why = page.onMac {
                OnMacView(onMac: why)
            }
            if done.worksOn != nil {
                AnswerButton(words: "Not yet") {
                    guard isOn, giving.standing.takesAnswers, giving.allows(.button) else { return }
                    whereabouts.questions(in: store).later()
                    whereabouts.talk(about: .card(done.card), in: store)
                }
                .disabled(!isOn || !giving.standing.takesAnswers || !giving.allows(.button))
            }
            if !isAway, let problem = giving.standing.problem { FailureLine(words: problem) }
            ForEach(page.under + [giving.standing.note].compactMap(\.self), id: \.self) { line in
                Text(verbatim: line).type(.footnote).foregroundStyle(Paint.muted)
            }
            if isAway { Text("Connect to answer.").type(.footnote).foregroundStyle(Paint.muted) }
        }
    }
}
