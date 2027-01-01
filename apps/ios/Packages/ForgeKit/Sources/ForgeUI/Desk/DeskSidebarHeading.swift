#if os(macOS)
import SwiftUI

/// The section's name and its small add button share a single line.
struct DeskSidebarHeading: View {
    let words: LocalizedStringKey
    let adding: LocalizedStringKey
    var open: (() -> Void)?
    let add: () -> Void

    var body: some View {
        HStack {
            if let open {
                Button(action: open) { Text(words).type(.caption).foregroundStyle(Paint.muted) }
                    .buttonStyle(.plain)
                    .hovered()
            } else {
                Text(words).type(.caption).foregroundStyle(Paint.muted)
                    .accessibilityAddTraits(.isHeader)
            }
            Spacer()
            Button(action: add) {
                Symbol.add.drawn(Desk.icon)
            }
                .accessibilityLabel(Text(adding))
                .buttonStyle(.plain)
                .foregroundStyle(Paint.muted)
                .help(Text(adding))
        }
        .padding(.horizontal, Desk.halo)
        .padding(.top, Space.xxl)
        .padding(.bottom, Space.xs)
    }
}
#endif
