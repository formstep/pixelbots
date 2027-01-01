import SwiftUI

/// The canvas, thicker toward the screen's edge: what passes under a phone's
/// bars stays to be seen, and never fights with the words on them. The blur
/// is the system's.
struct EdgeShade: View {
    let edge: VerticalEdge

    var body: some View {
        // The room it takes stays within the safe area; only its ground goes
        // on to the edge.
        Color.clear
            .frame(height: edge == .top ? Space.l : nil)
            .background { shade.ignoresSafeArea(edges: edge == .top ? .top : .bottom) }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }

    private var shade: some View {
        let ground = Paint.canvas.color(scheme)
        return LinearGradient(
            stops: [
                .init(color: ground.opacity(0), location: 0),
                // Most of it is there by the middle of a bar, where its words are.
                .init(color: ground.opacity(Phone.barShade), location: Phone.barMiddle),
                .init(color: ground.opacity(Phone.edgeShade), location: 1),
            ],
            startPoint: edge == .top ? .bottom : .top, endPoint: edge == .top ? .top : .bottom)
    }

    @Environment(\.colorScheme) private var scheme
}
