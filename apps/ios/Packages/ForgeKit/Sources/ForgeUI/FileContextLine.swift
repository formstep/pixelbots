import ForgeText
import SwiftUI

/// What goes with this message, with a way to leave it out.
struct FileContextLine: View {
    let file: FileContext
    let remove: () -> Void

    var body: some View {
        HStack(spacing: Space.s) {
            Text("With \(inALine(file.name)) · Version \(file.version)")
                .frame(maxWidth: .infinity, alignment: .leading)
            Button("×", action: remove)
                .buttonStyle(.plain)
                .padding(Space.s)
                .contentShape(.rect)
                .hovered()
                .help("Remove file")
                .accessibilityLabel("Remove file")
        }
        .type(.subheadline)
        .foregroundStyle(Paint.muted)
        .padding(.bottom, Space.s)
    }
}
