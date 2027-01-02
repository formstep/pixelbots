import SwiftUI

/// One field on both devices. When focused it has the full width, and
/// the action row sits below the draft without replacing the editor.
struct PromptLayout: Layout {
    let isStacked: Bool

    private func words(_ width: CGFloat, _ parts: Subviews) -> CGSize {
        let controls = CGFloat(parts.count - 1) * Space.tap
        let gaps = CGFloat(parts.count - 2) * Space.s
        let wide = max(0, width - Space.s - (isStacked ? Space.s : controls + gaps))
        let high = parts[parts.count - 2]
            .sizeThatFits(ProposedViewSize(width: wide, height: nil)).height
        return CGSize(width: wide, height: high)
    }

    func sizeThatFits(
        proposal: ProposedViewSize, subviews: Subviews, cache: inout ()
    ) -> CGSize {
        let width = proposal.replacingUnspecifiedDimensions().width
        let height = words(width, subviews).height
        return CGSize(width: width, height: isStacked ? height + Space.tap : max(Space.tap, height))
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
