#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// What you can do about a run in the Mac app: stop one that goes on, let one
/// that stopped on its way go on or give it up, and see its card.
struct RunActions: View {
    let store: FactoryStore
    let run: RunSummary
    var equalAnswers = false
    @Binding var problem: String?

    @Environment(\.isDesk) private var isDesk
    @Environment(Whereabouts.self) private var whereabouts
    @State private var asks = false

    var body: some View {
        let canAct = store.isHere && !run.hasEnded
        if isDesk, canAct || work != nil {
            Flowing {
                if canAct {
                    Group {
                        if run.canGoOn {
                            Button("Go on") { act { await store.goOn(with: run) } }
                                .buttonStyle(AnswerStyle(isFirst: !equalAnswers))
                        }
                        Button(run.isActive ? "Stop…" : "Give it up…") { asks = true }
                    }
                    .disabled(!store.isConnected)
                }
                if let work {
                    Button("Open work") { whereabouts.push(.card(work)) }
                }
            }
            .buttonStyle(AnswerStyle())
            .confirmationDialog(
                Text(verbatim: run.isActive ? "Stop \(inALine(run.bot))'s run?" : "Give up \(inALine(run.bot))'s run?"),
                isPresented: $asks,
                titleVisibility: .visible
            ) {
                Button(run.isActive ? "Stop run" : "Give it up", role: .destructive) { act { await store.stop(run) } }
                Button("Keep it", role: .cancel) {}
            }
        }
    }

    /// A run without a known card has no work page. Never replace it with
    /// the bots list, or promise a card the current board says is gone.
    private var work: Int? {
        guard let card = run.card else { return nil }
        if let boards = store.boards.value {
            return boards.contains { $0.numbers.contains(card) } ? card : nil
        }
        return store[card: card].value == nil ? nil : card
    }

    private func act(_ act: @escaping @MainActor () async -> String?) {
        Task { problem = await act() }
    }
}
#endif
