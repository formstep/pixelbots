import ForgeStore
import SwiftUI

/// What a sheet holds under its one button. It's as tall as that: never
/// shorter than the system's medium detent, never taller than its large one,
/// where it scrolls.
struct Sheet<Content: View>: View {
    let session: Session
    let title: Text
    @ViewBuilder let content: Content

    @Environment(\.dismiss) private var dismiss
    /// The bar's height over the content, and the content's own.
    @State private var bar: CGFloat = 0
    @State private var needs: CGFloat = 0
    /// The two, once they stand still.
    @State private var settled: CGFloat = 0
    /// What the medium detent gives, which the sheet opens at.
    @State private var medium: CGFloat?

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    if let reach = session.reach {
                        ReachLine(reach: reach, calendar: session.clock.calendar)
                    }
                    content
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, Space.margin)
                .padding(.bottom, Space.xl)
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { needs = $0 }
            }
            .onGeometryChange(for: CGFloat.self) { $0.safeAreaInsets.top } action: { bar = $0 }
            .navigationTitle(title)
            .toolbarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button {
                        dismiss()
                    } label: {
                        Symbol.failed.image
                    }
                    .accessibilityLabel("Close")
                }
            }
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height in
            if medium == nil { medium = height }
        }
        .task(id: bar + needs) {
            // While the sheet comes, its text is first laid out far too
            // narrow. A sheet that took that height stays at large: the
            // system doesn't follow it back.
            try? await Task.sleep(for: Motion.layout)
            if !Task.isCancelled { settled = bar + needs }
        }
        .presentationBackground(Paint.panel)
        .presentationDetents([detent])
        .presentationDragIndicator(.visible)
    }

    private var detent: PresentationDetent {
        guard let medium, settled > medium else { return .medium }
        return .height(settled)
    }
}
