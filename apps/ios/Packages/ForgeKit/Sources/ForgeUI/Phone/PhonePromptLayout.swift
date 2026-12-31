import SwiftUI

/// The phone keeps both discs beside the words. Only the words grow; their
/// field stays in the same place in the view tree while it gains lines.
struct PhonePromptLayout: Layout {
    private func words(_ width: CGFloat, _ parts: Subviews) -> CGSize {
        let controls = CGFloat(parts.count - 1) * Space.tap
        let gaps = CGFloat(parts.count - 2) * Space.s
        let wide = max(0, width - controls - gaps - Space.s)
        let high = parts[parts.count - 2]
            .sizeThatFits(ProposedViewSize(width: wide, height: nil)).height
        return CGSize(width: wide, height: high)
    }

    func sizeThatFits(
        proposal: ProposedViewSize, subviews: Subviews, cache: inout ()
    ) -> CGSize {
        let width = proposal.replacingUnspecifiedDimensions().width
        return CGSize(width: width, height: max(Space.tap, words(width, subviews).height))
    }

    func placeSubviews(
        in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()
    ) {
        let size = words(bounds.width, subviews)
        subviews[subviews.count - 2].place(
            at: CGPoint(x: bounds.minX + Space.s, y: bounds.minY),
            proposal: ProposedViewSize(size))
        let top = bounds.maxY - Space.tap
        if subviews.count > 2 {
            subviews[0].place(
                at: CGPoint(x: bounds.maxX - 2 * Space.tap - Space.s, y: top),
                proposal: .unspecified)
        }
        subviews[subviews.count - 1].place(
            at: CGPoint(x: bounds.maxX - Space.tap, y: top), proposal: .unspecified)
    }
}
