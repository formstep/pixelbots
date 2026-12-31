import ForgeStore
import ForgeText
import SwiftUI

/// Questions are in Now, never mixed into the history of work.
struct PhoneBotTimeline: View {
    let store: FactoryStore
    let seen: Seen
    let selected: String?

    var body: some View {
        let runs = (store.runs.value ?? []).filter { selected == nil || $0.bot == selected }
        let days = seen.timeline(of: runs)
        let asks = store.waitingAsks.filter { ask in
            let page = AskPage(ask, store.place(of: ask), store.leader, seen.moment)
            return selected == nil || page.bot == selected
        }
        let now = days.first { $0.name == "Now" }?.moments ?? []
        if !asks.isEmpty || !now.isEmpty {
            SectionLabel(name: "Now")
            ForEach(asks, id: \.id) { ask in
                let place = store.place(of: ask)
                let page = AskPage(ask, place, store.leader, seen.moment)
                let title = place.title.map(inALine) ?? page.head.spoken
                Opening(place: .ask(ask.id), spoken: title + ", needs you") {
                    Row(hasLead: selected == nil) {
                        LeadView(lead: Lead(page.bot.flatMap { seen.looks[$0] }))
                    } main: {
                        RowText(title: Text(verbatim: title), second: SecondLine(.status(.asksYou)))
                    } tail: {}
                }
            }
            ForEach(now, id: \.id) { moment in
                PhoneBotMoment(store: store, moment: moment, look: seen.looks[moment.bot], hasFace: selected == nil)
            }
        }
        ForEach(days.filter { $0.name != "Now" }, id: \.name) { day in
            let moments = day.moments.filter { !$0.needsYou }
            if !moments.isEmpty {
                SectionLabel(name: day.name)
                ForEach(moments, id: \.id) { moment in
                    PhoneBotMoment(store: store, moment: moment, look: seen.looks[moment.bot], hasFace: selected == nil)
                }
            }
        }
        if days.isEmpty && asks.isEmpty {
            EmptyLine("Nothing has happened yet.")
        }
    }
}
