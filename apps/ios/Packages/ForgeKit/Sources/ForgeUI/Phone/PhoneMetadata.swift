import ForgeText
import SwiftUI

/// Resolve the raw ID before formatting the display name, just as Chat does.
struct PhoneBotName: View {
    let bot: String
    let looks: Looks
    var linked = false

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.xs) {
            InlineFace(look: looks[bot], face: .subheadline)
            Text(verbatim: inALine(bot)).underline(linked)
        }
        .type(.subheadline)
    }
}

extension View {
    func metadataChip(failed: Bool = false, onPanel: Bool = false, labeled: Bool = false) -> some View {
        let fill: Paint = failed ? .bad : (onPanel ? .raised : .panel)
        return self
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, Space.s)
            .padding(.vertical, labeled ? Space.s : Space.xs)
            .frame(minWidth: labeled ? Space.tap : nil, minHeight: labeled ? Space.tap : nil)
            .background(fill.opacity(failed ? Fixed.failedChipTint : 1), in: .rect(cornerRadius: Corner.box))
    }
}
