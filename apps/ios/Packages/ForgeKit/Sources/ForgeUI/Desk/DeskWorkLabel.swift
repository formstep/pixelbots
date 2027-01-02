#if os(macOS)
import SwiftUI

/// Quiet section names on the simpler work pages, not Settings headings.
struct DeskWorkLabel: View {
    let name: String
    var isFirst = false

    var body: some View {
        Text(verbatim: name)
            .type(.subheadlineSemibold)
            .foregroundStyle(Paint.muted)
            .padding(.top, isFirst ? 0 : Space.xxl)
            .padding(.bottom, Space.s)
            .accessibilityAddTraits(.isHeader)
    }
}
#endif
