import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// Everything that waits for you, the oldest first (docs/spec-ios.md §5.6).
struct WaitingScreen: View {
    let session: Session
    let store: FactoryStore

    var body: some View {
        Page(
            session, store, .waiting,
            needs: Need.ofActivity.union([.bots, .projects, .asks]),
            problems: [store.asks.problem, store.bots.problem],
            isRead: store.asks.value != nil
        ) { _ in
            PageName(.waiting)
        } content: { _ in
            if store.waitingAsks.isEmpty {
                EmptyLine("Nothing waits for you.")
            }
            VStack(spacing: Space.m) {
                ForEach(store.waitingAsks, id: \.id) { ask in
                    AskNotice(what: ask.notice)
                }
            }
        }
    }
}

extension FactoryStore {
    /// The oldest first, so that a new one moves nothing you're reading.
    var waitingAsks: [ApprovalInfo] {
        (asks.value ?? []).sorted { ($0.createdAtMs, $0.id) < ($1.createdAtMs, $1.id) }
    }
}
