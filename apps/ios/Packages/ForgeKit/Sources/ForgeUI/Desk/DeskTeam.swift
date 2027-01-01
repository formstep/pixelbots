#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// Keep the lead first. Only idle pixelbots can be folded away.
struct DeskTeam: View {
    let store: FactoryStore
    let moment: Moment
    let selected: String?
    let deleting: Deleting

    @State private var showsQuiet = true
    @Environment(\.deskDestination) private var destination

    var body: some View {
        let waiting = Set(store.waitingAsks.compactMap {
            AskPage($0, store.place(of: $0), store.leader, moment).bot
        })
        let team = store.team
        let working = Set(team.filter { store.works($0) }.map(\.id))
        let quiet = team.filter {
            $0.id != store.lead?.id && $0.standing == nil && $0.run == nil
                && !working.contains($0.id) && !waiting.contains($0.id)
        }
        let ids = Set(quiet.map(\.id))
        rows(team.filter { !ids.contains($0.id) }, working: working, waiting: waiting)
        if !quiet.isEmpty {
            DeskQuiet(
                label: quiet.count == 1 ? "1 quiet bot" : "\(quiet.count) quiet bots",
                isOpen: $showsQuiet)
                .onChange(of: selected) { _, id in
                    if let id, ids.contains(id) { showsQuiet = true }
                }
            if showsQuiet { rows(quiet, working: working, waiting: waiting) }
        }
    }

    private func rows(_ bots: [BotInfo], working: Set<String>, waiting: Set<String>) -> some View {
        ForEach(bots, id: \.id) { bot in
            let chosen = selected == bot.id
            let works = working.contains(bot.id)
            let needsYou = waiting.contains(bot.id) || bot.state?.mark == .asks
            let state: Standing? = needsYou ? .asksYou : works ? .working : bot.state
            let name = inALine(bot.id)
            let detail = store.run(of: bot).flatMap { $0.cardTitle ?? $0.routine } ?? bot.description
            Button { destination.does(.bot(bot.id)) } label: {
                DeskSidebarLine(name: name) {
                    FaceView(look: store.looks[bot.id], pixel: Pixel.name, works: works, isAwake: true)
                } end: {
                    if let state, let mark = state.mark {
                        Symbol(mark).drawn(Desk.icon)
                            .foregroundStyle(Paint(markOf: state))
                            .livingMarks(state == .working)
                    }
                }
            }
            .buttonStyle(DeskRowStyle(isChosen: chosen))
            .help(Text(verbatim: [name, state?.word, inALine(detail)].compactMap { $0 }.joined(separator: " · ")))
            .accessibilityLabel(Text(verbatim: [name, state?.word].compactMap { $0 }.joined(separator: ", ")))
            .accessibilityAddTraits(chosen ? .isSelected : [])
            .deletes(.bot(bot.id), by: deleting, in: store)
        }
    }
}
#endif
