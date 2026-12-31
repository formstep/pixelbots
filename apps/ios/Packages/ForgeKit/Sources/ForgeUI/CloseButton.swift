import SwiftUI

/// Closes a sheet or a cover, from its bar.
struct CloseButton: View {
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        Button {
            dismiss()
        } label: {
            SystemSymbol.close.image
        }
        .accessibilityLabel("Close")
    }
}
