#if os(macOS)
import ForgeStore
import SwiftUI

/// A bottom inset reserves the end of the page; the head and Talk never move.
struct DeskReceipt: View {
    let store: FactoryStore

    var body: some View {
        ReceiptWidth {
            ReceiptLine(store: store)
        }
        .padding(.horizontal, Space.l)
        .frame(maxWidth: Desk.page)
        .padding(.bottom, Space.l)
        .frame(maxWidth: .infinity)
    }
}

/// Fit the words, up to the width of Chat's prompt. Propose the capped
/// width again so Text truncates inside the pill, not outside its ground.
private struct ReceiptWidth: Layout {
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        guard let line = subviews.first else { return .zero }
        let ideal = line.sizeThatFits(.unspecified)
        return CGSize(width: min(ideal.width, proposal.width ?? ideal.width), height: ideal.height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        guard let line = subviews.first else { return }
        line.place(at: bounds.origin, proposal: ProposedViewSize(bounds.size))
    }
}
#endif
