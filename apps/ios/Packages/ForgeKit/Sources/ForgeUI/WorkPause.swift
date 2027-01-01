import ForgeStore
import ForgeText
import SwiftUI

extension EnvironmentValues {
    /// Only the selected factory supplies the switch beside its prompt.
    @Entry var factoryWorkSession: Session? = nil
}

/// The same native-menu item in both apps. No confirmation: resume undoes it.
struct WorkMenuItem: View {
    let work: FactoryWork
    /// The phone supplies native pause/play symbols; the Mac keeps its label.
    var symbol: String?

    var body: some View {
        if work.isAvailable {
            Button {
                // Capture the choice now, rather than toggling a later state.
                let paused = work.isPaused
                Task { if paused { await work.resume() } else { await work.pause() } }
            } label: {
                if let symbol {
                    Label(work.isPaused ? LocalizedStringKey("Resume work") : "Pause all work", systemImage: symbol)
                } else {
                    Text(work.isPaused ? LocalizedStringKey("Resume work") : "Pause all work")
                }
            }
            .disabled(!work.canChange)
        }
    }
}

/// Last notice before the prompt, also kept above a question in its place.
/// It has no animation, ground, mark or accent of its own.
struct WorkPauseLine: View {
    @Environment(\.factoryWorkSession) private var session
    @Environment(\.isDesk) private var isDesk

    var body: some View {
        if let session, let work = session.shownWork, let at = work.pausedAtMs {
            TimelineView(.periodic(from: .now, by: KeptUp.tick)) { _ in
                let moment = Moment(session.clock.now(), calendar: session.clock.calendar)
                HStack(spacing: Space.s) {
                    Text("Paused since \(moment.pauseTime(at))")
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilitySortPriority(1)
                    Spacer(minLength: 0)
                    Button {
                        Task { await work.resume() }
                    } label: {
                        Text("Resume")
                            .foregroundStyle(Paint.text)
                            .frame(minWidth: isDesk ? 0 : Space.tap, minHeight: isDesk ? 0 : Space.tap)
                            .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .disabled(!work.canChange)
                }
                .type(.footnote)
                .foregroundStyle(Paint.muted)
                // The prompt's text, not its outer glass or microphone.
                .padding(.leading, isDesk ? (Fixed.prompt - Space.tap) / 2 + Space.s + Space.tap
                    : (Phone.promptHeight - Space.tap) / 2 + Space.s)
                .accessibilityElement(children: .contain)
            }
            .transaction { $0.animation = nil }
        }
    }
}

/// A failed switch remains visible even if work wasn't paused.
struct WorkProblemLine: View {
    @Environment(\.factoryWorkSession) private var session

    var body: some View {
        if let work = session?.shownWork, let problem = work.problem {
            FailureLine(words: flowing(problem)) { work.refresh() }
        }
    }
}
