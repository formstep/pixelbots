import SwiftUI

/// Only a way to the existing questions. It neither answers nor changes
/// what must be read before an answer; #328 replaces it with the shared tray.
struct PhoneQuestionsButton: View {
    let count: Int

    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.measures) private var measures

    var body: some View {
        Button { whereabouts.push(.questions) } label: {
            HStack(spacing: Space.s) {
                Symbol.waits.drawn(beside: .subheadline, measures)
                if count == 1 { Text("1 question waits") }
                else { Text("\(count) questions wait") }
            }
            .type(.subheadlineSemibold)
            .foregroundStyle(Paint.onAccent)
            .padding(.horizontal, Space.l)
            .frame(minHeight: Space.tap)
            .background(Paint.accentFill, in: .capsule)
            .contentShape(.capsule)
        }
        .buttonStyle(.plain)
    }
}
