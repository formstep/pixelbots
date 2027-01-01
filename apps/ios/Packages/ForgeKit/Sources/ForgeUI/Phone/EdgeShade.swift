import SwiftUI

/// The canvas, thicker toward the screen's edge: what passes under a phone's
/// bars stays to be seen, and never fights with the words on them. The blur
/// is the system's.
struct EdgeShade: View {
    let edge: VerticalEdge

    var body: some View {
        LinearGradient(
            stops: [
                .init(color: Paint.canvas.color(scheme).opacity(0), location: 0),
                .init(color: Paint.canvas.color(scheme).opacity(Phone.edgeShade), location: 1),
            ],
            startPoint: edge == .top ? .bottom : .top, endPoint: edge == .top ? .top : .bottom
        )
        .frame(height: edge == .top ? Space.l : nil)
        .ignoresSafeArea(edges: edge == .top ? .top : .bottom)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    @Environment(\.colorScheme) private var scheme
}
