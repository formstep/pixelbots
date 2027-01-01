#if os(macOS)
import SwiftUI

/// A quiet part name with All n at the end of the same line.
struct DeskProjectPart: View {
    let name: String
    var count: Int?
    var isFirst = false
    var open: (() -> Void)?

    var body: some View {
        HStack {
            Text(verbatim: name).accessibilityAddTraits(.isHeader)
            Spacer()
            if let open {
                Button(action: open) {
                    HStack(spacing: Space.xs) {
                        if let count { Text("All \(count)") } else { Text("All") }
                        Symbol.opens.drawn(Desk.icon)
                    }
                }
                .buttonStyle(.plain).hovered()
                .accessibilityLabel(Text(verbatim: count.map { "\(name), all \($0)" } ?? "\(name), all"))
            }
        }
        .type(.footnote).foregroundStyle(Paint.muted)
        .padding(.top, isFirst ? 0 : Space.xxl)
        .padding(.bottom, Space.s)
    }
}
#endif
