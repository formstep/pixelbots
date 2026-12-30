import SwiftUI

/// Measure the complete unsuppressed chrome inside a bounded scroll view.
/// A very long failure or reach line remains reachable independently of
/// the messages and never grows through the dock or keyboard.
struct ChatChrome<Content: View>: View {
    let room: CGFloat
    @Binding var candidate: CGFloat
    @ViewBuilder let content: Content

    var body: some View {
        Group {
            if candidate > room {
                ScrollView { measured }
                    .scrollBounceBehavior(.basedOnSize)
                    .scrollIndicators(.hidden)
            } else {
                measured
            }
        }
        .frame(height: min(candidate, max(0, room)))
    }

    private var measured: some View {
        content
            .frame(maxWidth: .infinity)
            .fixedSize(horizontal: false, vertical: true)
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { candidate = $0 }
    }
}
