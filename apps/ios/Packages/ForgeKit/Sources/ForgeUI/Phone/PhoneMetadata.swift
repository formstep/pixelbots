import SwiftUI

extension View {
    /// The invisible edges of adjacent touch targets meet across the same
    /// eight-point gap that Flowing gives noninteractive labels.
    func metadataChip(failed: Bool = false, onPanel: Bool = false, interactive: Bool = false) -> some View {
        let fill: Paint = failed ? .bad : (onPanel ? .raised : .panel)
        return self
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, Space.s)
            .padding(.vertical, Space.xs)
            .frame(minWidth: interactive ? Space.tap : nil, minHeight: interactive ? Space.tap - Space.s : nil)
            .background(fill.opacity(failed ? Fixed.failedChipTint : 1), in: .rect(cornerRadius: Corner.box))
            .padding(.vertical, interactive ? Space.xs : 0)
    }
}
