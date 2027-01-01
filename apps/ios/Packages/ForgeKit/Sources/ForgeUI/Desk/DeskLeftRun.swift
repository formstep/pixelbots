#if os(macOS)
import ForgeStore
import ForgeText
import SwiftUI

/// A run that waits for you without an ask, whole: why it stands still, and
/// what you can do about it.
struct DeskLeftRun: View {
    let left: LeftRun
    let store: FactoryStore
    let seen: Seen
    var isInPrompt = false
    @Environment(\.promptQuestionQueue) private var questionQueue

    @State private var problem: String?
    /// The same rest as an ask's answers have, where one takes another's place.
    @State private var isReady = false

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            HStack(alignment: .top, spacing: Space.m) {
                FaceView(look: seen.looks[left.run.bot], pixel: Pixel.row).padding(.top, Space.xs)
                VStack(alignment: .leading, spacing: Space.xs) {
                    Text(verbatim: left.head)
                        .type(.headline)
                        .foregroundStyle(Paint.text)
                        .accessibilityAddTraits(.isHeader)
                    Text(verbatim: "\(left.title) · \(seen.moment.when(left.run.updatedAtMs))")
                        .type(.footnote)
                        .foregroundStyle(Paint.muted)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                if let questionQueue { QuestionControls(queue: questionQueue) }
            }
            Text(verbatim: left.words).type(.subheadline).foregroundStyle(Paint.text)
            if let problem { FailureLine(words: problem) }
            RunActions(store: store, run: left.run, equalAnswers: isInPrompt, problem: $problem)
                .disabled(!isReady || seen.isAway)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(isInPrompt ? 0 : Space.xl)
        .background(Paint.panel, in: .rect(cornerRadius: Corner.bubble))
        .task {
            try? await Task.sleep(for: Desk.rest)
            if !Task.isCancelled { isReady = true }
        }
    }
}
#endif
