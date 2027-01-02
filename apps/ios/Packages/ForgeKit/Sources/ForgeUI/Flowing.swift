import SwiftUI

/// Buttons beside each other, and in the next line what has no room.
struct Flowing: Layout {
    var verticalSpacing = Space.s

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let places = places(in: proposal.width ?? .infinity, subviews)
        return CGSize(
            width: places.map(\.maxX).max() ?? 0, height: places.map(\.maxY).max() ?? 0)
    }

    func placeSubviews(
        in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()
    ) {
        for (view, place) in zip(subviews, places(in: bounds.width, subviews)) {
            view.place(
                at: CGPoint(x: bounds.minX + place.minX, y: bounds.minY + place.minY),
                proposal: ProposedViewSize(place.size))
        }
    }

    private func places(in width: CGFloat, _ subviews: Subviews) -> [CGRect] {
        var (x, y, high): (CGFloat, CGFloat, CGFloat) = (0, 0, 0)
        return subviews.map { view in
            let natural = view.sizeThatFits(.unspecified)
            let size = view.sizeThatFits(ProposedViewSize(width: min(width, natural.width), height: nil))
            if x > 0, x + size.width > width { (x, y, high) = (0, y + high + verticalSpacing, 0) }
            defer { (x, high) = (x + size.width + Space.s, max(high, size.height)) }
            return CGRect(origin: CGPoint(x: x, y: y), size: size)
        }
    }
}
