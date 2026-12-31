import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

struct PhoneStopWork: View {
    let store: FactoryStore
    let run: RunSummary

    @State private var asks = false
    @State private var stopping = false
    @State private var problem: String?
    @State private var stopped = 0
    @Environment(\.measures) private var measures

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xs) {
            Button { asks = true } label: {
                HStack(spacing: Space.s) {
                    Symbol.stopped.drawn(beside: .subheadline, measures).foregroundStyle(Paint.bad)
                    Text("Stop").type(.subheadlineSemibold).foregroundStyle(Paint.text)
                }
                .frame(minWidth: Space.tap, minHeight: Space.tap)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .disabled(!store.isConnected || stopping)
            .accessibilityLabel(Text("Stop \(inALine(run.bot))"))
            .confirmationDialog(Text("Stop \(inALine(run.bot))?"), isPresented: $asks, titleVisibility: .visible) {
                Button("Stop", role: .destructive, action: stop)
                Button("Keep going", role: .cancel) {}
            }
            if !store.isConnected {
                Text("Connect to stop").type(.footnote).foregroundStyle(Paint.muted)
            } else if let problem {
                FailureLine(words: problem)
            }
        }
        .sensoryFeedback(.impact(weight: .medium), trigger: stopped)
    }

    private func stop() {
        guard store.isConnected, !stopping else { return }
        stopping = true
        Task { @MainActor in
            problem = await store.stop(run)
            stopping = false
            if problem == nil, store.isConnected { stopped += 1 }
        }
    }
}
