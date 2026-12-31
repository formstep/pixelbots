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
        let needs = store.busyBoards.union(Need.ofActivity).union([.bots, .projects, .asks, .boards])
        let asks = store.waitingAsks
        // The oldest until you choose one.
        let shown = asks.first { $0.id == whereabouts.ask } ?? asks.first
        TimelineView(.periodic(from: .now, by: KeptUp.tick)) { _ in
            let seen = Seen(store, at: session.moment, isAway: session.reach != nil)
            DeskReading(isEmpty: store.asks.value?.isEmpty == true, empty: "Nothing waits for you.") {
                DeskLoaded(store.asks, from: Desk.rowIn) { session.retry(needs) } content: { _ in
                    ForEach(asks, id: \.id) { ask in
                        let page = AskPage(ask, store.place(of: ask), store.leader, seen.moment)
                        AskRow(
                            page: page, look: page.bot.flatMap { seen.looks[$0] },
                            isChosen: ask.id == shown?.id
                        ) { whereabouts.ask = ask.id }
                    }
                }
            } shown: {
                if let shown { DeskAsk(info: shown, store: store, seen: seen).id(shown.id) }
            }
            .animation(isStill ? nil : Motion.fade, value: asks.map(\.id))
        }
        .underDeskHead("Waiting for you") {}
        .modifier(KeptUp(store: store, needs: needs))
    }
}

/// An ask in the list of them: whose, what, and where.
private struct AskRow: View {
    let page: AskPage
    let look: Look?
    let isChosen: Bool
    let choose: () -> Void

    @Environment(\.measures) private var measures

    var body: some View {
        Button(action: choose) {
            HStack(alignment: .top, spacing: Space.m) {
                Group {
                    if page.bot == nil {
                        LeadSymbol(symbol: .asks, paint: .accentFill)
                    } else {
                        FaceView(look: look, pixel: Pixel.tab)
                    }
                }
                .frame(width: Desk.tile)
                VStack(alignment: .leading, spacing: Space.xs) {
                    Text.coded(page.head, measures, in: .subheadlineSemibold)
                        .type(.subheadlineSemibold)
                        .foregroundStyle(Paint.text)
                    if let place = page.place {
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
