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
        let waitingCards = Set(asks.compactMap { store.place(of: $0).card })
        let now = (days.first { $0.name == "Now" }?.moments ?? []).filter { moment in
            if case .card(let number) = moment.place { return !waitingCards.contains(number) }
            return true
        }
        // The strip and timeline refresh separately. A bot can already
        // show work before its run or question arrives.
        let isIdle = store.isConnected && !seen.isAway
            && store.bots.problem == nil && store.bots.value?.contains {
                (selected == nil || $0.id == selected) && ($0.run != nil || $0.standing != nil)
            } == false
            && !runs.contains(where: \.isActive)
            && store.runs.value != nil && store.runs.problem == nil
            && store.asks.value != nil && store.asks.problem == nil
        if !asks.isEmpty || !now.isEmpty || isIdle {
            PhoneSection(name: "Now")
            if asks.isEmpty && now.isEmpty {
                if let selected {
                    EmptyLine("\(inALine(selected)) isn’t working right now.")
                } else {
                    EmptyLine("No bots are working right now.")
                }
            }
            ForEach(asks, id: \.id) { ask in
                let place = store.place(of: ask)
                let page = AskPage(ask, place, store.leader, seen.moment)
                let title = place.title.map(inALine) ?? page.head.spoken
                Opening(place: .ask(ask.id), spoken: [page.bot.map(inALine), title, "needs you"].compactMap { $0 }.joined(separator: ", ")) {
                    PhoneWorkLine(
                        title: title, second: SecondLine(.status(.asksYou)),
                        look: page.bot.flatMap { seen.looks[$0] }, hasFace: selected == nil)
                }
            }
            ForEach(now, id: \.id) { moment in
                PhoneBotMoment(store: store, moment: moment, look: seen.looks[moment.bot], hasFace: selected == nil)
            }
        }
        ForEach(days.filter { $0.name != "Now" }, id: \.name) { day in
            let moments = day.moments.filter { moment in
                guard !moment.needsYou else { return false }
                if case .card(let number) = moment.place { return !waitingCards.contains(number) }
                return true
            }
            if !moments.isEmpty {
                PhoneSection(name: LocalizedStringKey(day.name))
                ForEach(moments, id: \.id) { moment in
                    PhoneBotMoment(store: store, moment: moment, look: seen.looks[moment.bot], hasFace: selected == nil)
                }
            }
        }
    }
}
