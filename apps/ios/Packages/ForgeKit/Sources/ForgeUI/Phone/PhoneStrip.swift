import SwiftUI

/// Horizontal choices reach the page edges. Only an edge hiding more
/// content fades. Geometry changes update the mask at the ends, not on
/// every point of a drag.
struct PhoneStrip<Content: View>: View {
    var inset: CGFloat = Phone.pageInset
    @ViewBuilder var content: Content
    @State private var edges = StripEdges()

    var body: some View {
        ScrollView(.horizontal) {
            content.padding(.horizontal, Space.l)
        }
        .scrollIndicators(.never)
        .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
        .onScrollGeometryChange(for: StripEdges.self) { geometry in
            StripEdges(start: geometry.visibleRect.minX, end: geometry.visibleRect.maxX, width: geometry.contentSize.width)
        } action: { _, now in
            edges = now
        }
        .mask {
            HStack(spacing: 0) {
                fade(edges.before, from: .leading, to: .trailing)
                Color.black
                fade(edges.after, from: .trailing, to: .leading)
            }
        }
        .padding(.horizontal, -inset)
    }

    private func fade(_ active: Bool, from: UnitPoint, to: UnitPoint) -> some View {
        LinearGradient(
            colors: [.black.opacity(active ? 0.24 : 1), .black],
            startPoint: from, endPoint: to
        )
        .frame(width: Space.xxl)
    }
}

struct StripEdges: Equatable {
    var before: Bool
    var after: Bool

    init(start: CGFloat = 0, end: CGFloat = 0, width: CGFloat = 0) {
        before = start > Space.l
        after = width - end > Space.l
    }
}
