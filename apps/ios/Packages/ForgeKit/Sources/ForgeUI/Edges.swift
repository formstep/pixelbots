import SwiftUI

// Where a list scrolls under the bar and the dock it's gone before it
// reaches them. These fades are the canvas, drawn by the app: the system's
// own scroll edge effect is off on the tabs' first screens.

/// The canvas from the top of the screen down to the bar's lower edge, or to
/// the lower edge of what stands under the bar, and a fade below it.
struct TopEdge<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        VStack(spacing: 0) {
            content
            Color.clear.frame(height: 0)
        }
        .frame(maxWidth: .infinity)
        .background(Paint.canvas, ignoresSafeAreaEdges: .top)
        .overlay(alignment: .bottom) {
            Fade(from: .top)
                .frame(height: Space.l)
                .offset(y: Space.l)
        }
    }
}

/// The canvas under the dock and `space-s` over it, and a fade above that,
/// clear at `space-2xl`. Whatever height the dock has, it stands on it.
struct BottomEdge: View {
    /// What's free between the bar and the dock, when it's too little to
    /// show any of the list: then all of it is canvas.
    var over: CGFloat?

    var body: some View {
        VStack(spacing: 0) {
            if over == nil {
                Fade(from: .bottom)
                    .frame(height: Space.xxl - Space.s)
            }
            Rectangle()
                .fill(Paint.canvas)
                .ignoresSafeArea(edges: [.bottom, .horizontal])
        }
        .padding(.top, -(over ?? Space.xxl))
        // What's under it can still be tapped.
        .allowsHitTesting(false)
    }
}

/// Canvas at one edge, clear at the other. With Reduce Transparency there's
/// none: things end where it would start.
private struct Fade: View {
    let from: UnitPoint

    @Environment(\.accessibilityReduceTransparency) private var isSolid

    var body: some View {
        if !isSolid {
            let to = from == .top ? UnitPoint.bottom : .top
            Rectangle()
                .fill(Paint.canvas)
                .mask(LinearGradient(colors: [.black, .clear], startPoint: from, endPoint: to))
                .allowsHitTesting(false)
        } else {
            Color.clear
        }
    }
}
