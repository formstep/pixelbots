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
    /// Whether the way to the run is among them, off its own page.
    var opensRun = false
    var equalAnswers = false
    @Binding var problem: String?

    @Environment(\.isDesk) private var isDesk
    @Environment(Whereabouts.self) private var whereabouts
    @State private var asks = false

    var body: some View {
        let canAct = store.isHere && !run.hasEnded
        if isDesk, canAct || run.card != nil {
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
                if opensRun {
                    Button("See what it did") { whereabouts.push(.run(run.number)) }
                }
                if let card = run.card {
                    Button("Open card") { whereabouts.push(.card(card)) }
                        .help(Text(verbatim: "#\(card)"))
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

    private func act(_ act: @escaping @MainActor () async -> String?) {
        Task { problem = await act() }
    }
}
#endif
