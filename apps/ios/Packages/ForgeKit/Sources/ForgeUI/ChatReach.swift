import ForgeStore
import SwiftUI

/// The reach line in a chat. It opens at its end, so the line stays under
/// the bar at every size, and where it'd fill the screen it folds to its
/// first line.
struct ChatReach: View {
    let reach: Reach
    let calendar: Calendar

    @State private var isOpen = false
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        let words = reach.words(in: calendar)
        if size.isAccessibilitySize, !words.isEmpty {
            Button {
                isOpen.toggle()
            } label: {
                HStack(alignment: .firstTextBaseline, spacing: Space.m) {
                    VStack(alignment: .leading, spacing: Space.xs) {
                        Text(verbatim: reach.head)
                            .type(.body)
                            .foregroundStyle(Paint.text)
                        if isOpen {
                            Text(verbatim: words)
                                .type(.subheadline)
                                .foregroundStyle(Paint.muted)
                        }
                    }
                    .multilineTextAlignment(.leading)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    let symbol = isOpen ? Symbol.menu : .opens
                    symbol.drawn(beside: .subheadline, measures)
                        .foregroundStyle(Paint.muted)
                }
                .padding(.vertical, Space.m)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .hovered()
            .accessibilityLabel(Text(verbatim: "\(reach.head). \(words)"))
        } else {
            ReachLine(reach: reach, calendar: calendar)
        }
    }
}
