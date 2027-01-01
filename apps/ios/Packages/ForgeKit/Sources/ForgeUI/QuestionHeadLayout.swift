import SwiftUI

/// A one-line question centers on its face and controls. Once its text
/// wraps beyond their tap-height row, all three start at the top instead.
struct QuestionHeadLayout: Layout {
    /// Which part takes the room the others leave.
    let flexible: Int
    let spacing: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let sizes = sizes(proposal, subviews)
        return CGSize(width: sizes.map(\.width).reduce(0, +) + gaps(subviews.count),
                      height: sizes.map(\.height).max() ?? 0)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let sizes = sizes(ProposedViewSize(width: bounds.width, height: nil), subviews)
        let centers = (sizes.map(\.height).max() ?? 0) <= Space.tap
        var x = bounds.minX
        for index in subviews.indices {
            let size = sizes[index]
            subviews[index].place(at: CGPoint(x: x, y: bounds.minY + (centers ? (bounds.height - size.height) / 2 : 0)),
                                  proposal: ProposedViewSize(size))
            x += size.width + spacing
        }
    }

    private func gaps(_ count: Int) -> CGFloat { CGFloat(max(0, count - 1)) * spacing }

    private func sizes(_ proposal: ProposedViewSize, _ subviews: Subviews) -> [CGSize] {
        var sizes = subviews.map { $0.sizeThatFits(.unspecified) }
        guard sizes.indices.contains(flexible) else { return sizes }
        if let width = proposal.width, width.isFinite {
            let fixed = sizes.enumerated().filter { $0.offset != flexible }.map(\.element.width).reduce(0, +)
            sizes[flexible] = subviews[flexible].sizeThatFits(
                ProposedViewSize(width: max(0, width - fixed - gaps(subviews.count)), height: nil))
        }
        return sizes
    }
}
