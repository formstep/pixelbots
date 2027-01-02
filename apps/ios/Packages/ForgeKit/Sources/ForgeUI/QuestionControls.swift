import SwiftUI

extension EnvironmentValues {
    /// Only the question in the prompt has queue controls in its head.
    @Entry var promptQuestionQueue: Questions? = nil
}

/// The head owns this trailing column, so its words can never run beneath
/// Later or the queue's arrows. Every control keeps its phone tap target.
struct QuestionControls: View {
    let queue: Questions
    var spansRow = false
    @Environment(\.measures) private var measures

    var body: some View {
        HStack(spacing: Space.s) {
            if queue.ids.count > 1 {
                Button { queue.move(-1) } label: {
                    Symbol.back.drawn(beside: .subheadline, measures)
                        .frame(width: Space.tap, height: Space.tap).contentShape(.rect)
                        .hovered(wider: 0, taller: 0)
                }
                .disabled(queue.index == 0)
                .accessibilityLabel("Previous question")
                Text(verbatim: queue.position).type(.footnote).foregroundStyle(Paint.muted)
                Button { queue.move(1) } label: {
                    Symbol.opens.drawn(beside: .subheadline, measures)
                        .frame(width: Space.tap, height: Space.tap).contentShape(.rect)
                        .hovered(wider: 0, taller: 0)
                }
                .disabled(queue.index == queue.ids.count - 1)
                .accessibilityLabel("Next question")
            }
            if spansRow { Spacer(minLength: 0) }
            Button { queue.later() } label: {
                Text("Later").type(.subheadlineSemibold)
                    .frame(minWidth: Space.tap, minHeight: Space.tap).contentShape(.rect)
                    .hovered(wider: 0, taller: 0)
            }
        }
        .fixedSize(horizontal: !spansRow, vertical: true)
        .buttonStyle(.plain)
        .foregroundStyle(Paint.muted)
    }
}
