import SwiftUI

// Where a list of the Mac app scrolls under the head and the dock it's gone
// before it reaches them. These fades are the canvas, drawn by the app. A
// phone has none of them: its lists run to the screen's edges behind the bar,
// the prompt and the tabs, with the system's soft blur alone.

/// The canvas from the top of the screen down to the bar's lower edge, or to
/// the lower edge of what stands under the bar, and a fade below it once the
/// list has moved: a first line right under the bar would be dimmed at rest.
struct TopEdge<Content: View>: View {
    /// How much of the fade there is, from 0 to 1.
    let faded: CGFloat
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
                .opacity(faded)
        }
    }
}

extension ScrollGeometry {
    /// How much of `TopEdge`'s fade there is: none while the list rests at
    /// its top or is pulled down, and all of it once `space-l` has gone
    /// under the bar.
    var faded: CGFloat {
        min(max(0, (contentOffset.y + contentInsets.top) / Space.l), 1)
    }

    /// Whether somebody scrolled to the last line. Never where all of it
    /// fits: its end is on the screen, and nobody went there.
    var isScrolledToEnd: Bool {
        let end = contentSize.height + contentInsets.bottom - visibleRect.height
        guard end + contentInsets.top > Space.xs else { return false }
        return contentOffset.y >= end - Space.xs
    }
}

/// The canvas under the dock and `space-s` over it, and a fade above that,
/// clear at `space-2xl`. Whatever height the dock has, it stands on it.
struct BottomEdge: View {
    /// What's free between the bar and the dock, when it's too little to
    /// show any of the list: then all of it is canvas. Nothing where the
    /// list has ended before the dock.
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

/// Ends the messages of a chat in the Mac app before the separate To newest
/// slot.
struct ChatFade: View {
    @Environment(\.accessibilityReduceTransparency) private var isSolid

    var body: some View {
        Rectangle()
            .fill(Paint.canvas)
            .mask {
                if isSolid { Color.black }
                else { LinearGradient(colors: [.clear, .black], startPoint: .top, endPoint: .bottom) }
            }
            .frame(height: Space.xxl)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }
}
