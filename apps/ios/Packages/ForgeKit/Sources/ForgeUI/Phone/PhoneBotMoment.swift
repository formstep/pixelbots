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
            let run = store.runs.value?.first { "run \($0.number)" == moment.id }
            if case .card(let number) = moment.place,
                let project = store.boards.value?.first(where: { $0.numbers.contains(number) })?.project
            {
                if var state = run?.state {
                    state.word = inALine(project)
                    return SecondLine(.status(state))
                }
                return SecondLine(.words(inALine(project)))
            }
            return SecondLine(run.map { .status($0.state) })
        }
        var finished = Standing.done
        finished.word = "finished"
        return SecondLine(.status(finished))
    }

    var body: some View {
        let number: Int? = if case .card(let id) = moment.place { id } else { nil }
        Opening(place: moment.place, spoken: moment.spoken + (moment.outcome.map { ". \($0)" } ?? "")) {
            PhoneWorkLine(
                title: moment.about, second: second, look: look, hasFace: hasFace,
                time: moment.isNow ? nil : moment.time, number: number)
        }
        .opensInlineCard()
    }
}
