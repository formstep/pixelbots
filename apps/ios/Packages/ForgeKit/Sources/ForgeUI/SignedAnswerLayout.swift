import SwiftUI

/// Keep the two signed actions equally prominent. They share a row only
/// when each label and its authentication icon fit in the same half.
struct SignedAnswerLayout: Layout {
    let stack: Bool

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let ideal = subviews.map { $0.sizeThatFits(.unspecified).width }.max() ?? 0
        let width = proposal.width ?? (ideal * 2 + Space.s)
        let across = !stack && width >= ideal * 2 + Space.s
        let cell = ProposedViewSize(width: across ? (width - Space.s) / 2 : width, height: nil)
        let height = subviews.map { $0.sizeThatFits(cell).height }.max() ?? 0
        return CGSize(width: width, height: across ? height : height * 2 + Space.s)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let half = (bounds.width - Space.s) / 2
        let across = !stack && subviews.allSatisfy { $0.sizeThatFits(.unspecified).width <= half }
        let width = across ? half : bounds.width
        let height = across ? bounds.height : (bounds.height - Space.s) / 2
        for i in subviews.indices {
            let center = CGPoint(
                x: across ? bounds.minX + width / 2 + CGFloat(i) * (width + Space.s) : bounds.midX,
                y: across ? bounds.midY : bounds.minY + height / 2 + CGFloat(i) * (height + Space.s))
            subviews[i].place(at: center, anchor: .center, proposal: ProposedViewSize(width: width, height: height))
        }
    }
}
