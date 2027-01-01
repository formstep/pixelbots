#if os(macOS)
import SwiftUI

/// The add button has its own target, clear of the timeline link.
struct DeskSidebarHeading: View {
    let words: LocalizedStringKey
    let adding: LocalizedStringKey
    var open: (() -> Void)?
    var isChosen = false
    let add: () -> Void

    var body: some View {
        HStack(spacing: Desk.divide) {
            if let open {
                Button(action: open) {
                    Text(words).type(.caption).foregroundStyle(isChosen ? Paint.text : .muted)
                        .frame(height: Desk.tile)
                }
                .buttonStyle(DeskRowStyle(isChosen: isChosen))
                .accessibilityAddTraits(isChosen ? .isSelected : [])
                .help("Show all bots")
            } else {
                Text(words).type(.caption).foregroundStyle(Paint.muted)
                    .padding(.leading, Desk.halo)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .accessibilityAddTraits(.isHeader)
            }
            DeskButton(symbol: .add, spoken: adding, act: add)
        }
        .frame(height: Desk.tile + 2 * Space.xs)
        .padding(.top, Space.m)
    }
}
#endif
