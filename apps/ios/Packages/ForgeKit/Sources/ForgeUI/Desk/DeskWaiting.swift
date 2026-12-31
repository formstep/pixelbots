#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// Everything that waits for you, the oldest first, and the chosen one whole
/// beside it.
struct DeskWaiting: View {
    let session: Session
    let store: FactoryStore

    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.accessibilityReduceMotion) private var isStill

    var body: some View {
        let needs = store.busyBoards.union(Need.ofActivity).union([.bots, .projects, .asks, .runs, .boards])
        let asks = store.waitingAsks
        let left = store.leftRuns
        // The oldest until you choose one.
        let run = left.first { $0.run.number == whereabouts.leftRun } ?? (asks.isEmpty ? left.first : nil)
        let shown = run == nil ? asks.first { $0.id == whereabouts.ask } ?? asks.first : nil
        TimelineView(.periodic(from: .now, by: KeptUp.tick)) { _ in
            let seen = Seen(store, at: session.moment, isAway: session.reach != nil)
            DeskReading(isEmpty: store.asks.value?.isEmpty == true && left.isEmpty, empty: "Nothing waits for you.") {
                DeskLoaded(store.asks, from: Desk.halo) { session.retry(needs) } content: { _ in
                    ForEach(asks, id: \.id) { ask in
                        let page = AskPage(ask, store.place(of: ask), store.leader, seen.moment)
                        WaitingRow(
                            head: page.head, place: page.place, hasBot: page.bot != nil,
                            look: page.bot.flatMap { seen.looks[$0] }, isChosen: ask.id == shown?.id
                        ) {
                            whereabouts.ask = ask.id
                            whereabouts.leftRun = nil
                        }
                    }
                    ForEach(left, id: \.run.number) { one in
                        WaitingRow(
                            head: one.head, place: one.title, hasBot: true, look: seen.looks[one.run.bot],
                            isChosen: one == run
                        ) { whereabouts.leftRun = one.run.number }
                    }
                }
            } shown: {
                if let run { DeskLeftRun(left: run, store: store, seen: seen).id(run.run.number) }
                if let shown { DeskAsk(info: shown, store: store, seen: seen).id(shown.id) }
            }
            .animation(isStill ? nil : Motion.fade, value: asks.map(\.id) + left.map(\.run.number))
        }
        .underDeskHead("Waiting for you") {}
        .modifier(KeptUp(store: store, needs: needs))
    }
}

/// One in the list of what waits: whose, what, and where.
private struct WaitingRow: View {
    let head: String
    let place: String?
    let hasBot: Bool
    let look: Look?
    let isChosen: Bool
    let choose: () -> Void

    @Environment(\.measures) private var measures

    var body: some View {
        Button(action: choose) {
            HStack(alignment: .top, spacing: Space.m) {
                Group {
                    if !hasBot {
                        LeadSymbol(symbol: .waits, paint: .accentFill)
                    } else {
                        FaceView(look: look, pixel: Pixel.row)
                    }
                }
                .frame(width: Space.lead)
                VStack(alignment: .leading, spacing: Space.xs) {
                    Text.coded(head, measures, in: .subheadlineSemibold)
                        .type(.subheadlineSemibold)
                        .foregroundStyle(Paint.text)
                    if let place {
                        Text(verbatim: place)
                            .type(.footnote)
                            .foregroundStyle(Paint.muted)
                    }
                }
                .multilineTextAlignment(.leading)
                Spacer(minLength: 0)
            }
            .padding(.vertical, Space.xs)
        }
        .buttonStyle(DeskRowStyle(isChosen: isChosen))
        .accessibilityAddTraits(isChosen ? .isSelected : [])
    }
}
#endif
