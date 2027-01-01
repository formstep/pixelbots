#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// Stop's named scope is captured for the dialog, never expanded by a
/// later click. The backend still cancels the helpers those runs asked.
struct DeskStopWork: View {
    let store: FactoryStore
    let card: CardInfo
    let failed: (String?) -> Void

    @State private var asked: WorkStopScope?
    @State private var shows = false
    @State private var revision = 0
    @State private var stopping = false
    @Environment(\.measures) private var measures

    private var scope: WorkStopScope {
        WorkStopScope(card: card.number, title: card.title, runs: store.runs(in: .card(card.number)))
    }

    var body: some View {
        Button { ask() } label: {
            HStack(spacing: Space.s) {
                Symbol.stopped.drawn(beside: .body, measures).foregroundStyle(Paint.bad)
                Text("Stop").type(.body).foregroundStyle(Paint.text)
            }
        }
        .buttonStyle(AnswerStyle(isQuiet: true))
        .disabled(stopping || !store.isConnected || scope.runs.isEmpty)
        .background {
            KeyListener { event, window in
                guard window.isSheet, event.keyCode == 53, asked != nil else { return false }
                shows = false
                asked = nil
                return true
            }
        }
        .confirmationDialog(
            Text(verbatim: "Stop \(inALine(asked?.title ?? card.title))?"),
            isPresented: $shows, titleVisibility: .visible, presenting: asked
        ) { captured in
            let at = revision
            Button("Stop", role: .destructive) { confirm(captured, at: at) }
            Button("Keep working", role: .cancel) { asked = nil }
                .keyboardShortcut(.defaultAction)
        } message: { captured in
            Text(verbatim: captured.words)
        }
        .onChange(of: scope) { _, now in
            // Dismiss the old native dialog before presenting the new list.
            // A held callback still compares the exact captured scope.
            if asked != nil { ask(now) }
        }
        .task(id: revision) {
            guard asked != nil, !shows else { return }
            try? await Task.sleep(for: Desk.rest)
            guard !Task.isCancelled, asked != nil else { return }
            shows = true
        }
    }

    private func ask(_ now: WorkStopScope? = nil) {
        shows = false
        asked = now ?? scope
        if asked?.runs.isEmpty == true { asked = nil }
        revision += 1
    }

    private func confirm(_ captured: WorkStopScope, at: Int) {
        guard store.isConnected, !stopping, at == revision, asked == captured, captured == scope else {
            if asked != nil { ask() }
            return
        }
        let runs = store.runs(in: .card(card.number)).filter(\.isActive)
        asked = nil
        stopping = true
        Task {
            for run in runs {
                if let why = await store.stop(run) { failed(why); break }
            }
            stopping = false
        }
    }
}
#endif
