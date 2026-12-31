import ForgeStore
import ForgeText
import SwiftUI

struct PhoneBotMoment: View {
    let store: FactoryStore
    let moment: Moments
    let look: Look?
    let hasFace: Bool

    /// A failure must never acquire the fallback word "finished" merely
    /// because forged supplied no outcome sentence.
    var second: SecondLine {
        if moment.does == "got stuck on" {
            var failed = Standing.failed
            failed.word = "got stuck"
            return SecondLine(.status(failed), moment.outcome.map(SecondLine.Part.words))
        }
        if moment.isNow {
            if case .card(let number) = moment.place,
                let project = store.boards.value?.first(where: { $0.numbers.contains(number) })?.project
            {
                return SecondLine(.words(inALine(project)))
            }
            let run = store.runs.value?.first { "run \($0.number)" == moment.id }
            return SecondLine(run.map { .status($0.state) })
        }
        return SecondLine(.words("finished"))
    }

    var body: some View {
        Opening(place: moment.place, spoken: moment.spoken + (moment.outcome.map { ". \($0)" } ?? "")) {
            Row(hasLead: hasFace) {
                LeadView(lead: Lead(look))
            } main: {
                RowText(
                    title: Text(verbatim: moment.about),
                    second: second)
            } tail: {
                if !moment.isNow {
                    Text(verbatim: moment.time).type(.footnote).foregroundStyle(Paint.muted)
                }
            }
        }
    }
}
