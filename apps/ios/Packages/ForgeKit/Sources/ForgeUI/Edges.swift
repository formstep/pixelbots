import SwiftUI

/// The canvas from the top of the screen down to the bar's lower edge, or to
/// the lower edge of what stands under the bar, and a fade below it once the
/// list has moved: a first line right under the bar would be dimmed at rest.
struct TopEdge<Content: View>: View {
    @Environment(\.accessibilityReduceTransparency) private var solid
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
            if !solid {
                Rectangle().fill(Paint.canvas)
                    .mask(LinearGradient(colors: [.black, .clear], startPoint: .top, endPoint: .bottom))
                    .frame(height: Space.l)
                    .offset(y: Space.l)
                    .opacity(faded)
                    .allowsHitTesting(false)
            }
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

/// A half-point stroke can lose entire edges on a non-Retina Mac.
extension EnvironmentValues {
    var outlineWidth: CGFloat { max(Space.hair, pixelLength) }
}

extension InsettableShape {
    func hairline(_ paint: Paint = .fieldEdge) -> some View {
        Hairline(shape: self, paint: paint)
    }
}

private struct Hairline<Outline: InsettableShape>: View {
    let shape: Outline
    let paint: Paint
    @Environment(\.outlineWidth) private var width

    var body: some View {
        shape.strokeBorder(paint, lineWidth: width)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }
}
