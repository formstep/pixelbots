import ForgeStore
import SwiftUI

/// What a sheet holds under its one button. It's as tall as that: never
/// shorter than the system's medium detent, never taller than its large one,
/// where it scrolls.
struct Sheet<Content: View>: View {
    /// None before there's a Mac.
    let session: Session?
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
    @State private var pageHeight: CGFloat?

    private var requestedHeight: CGFloat { pageHeight ?? (bar + needs) }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    if let session, let reach = session.reach {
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
                // In the app's face, as a pushed screen's title is. The
                // system's own would be San Francisco.
                ToolbarItem(placement: .principal) { SheetTitle(title: title) }
                ToolbarItem(placement: .cancellationAction) {
                    Button {
                        dismiss()
                    } label: {
                        SystemSymbol.close.image
                    }
                    .accessibilityLabel("Close")
                }
            }
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height in
            if medium == nil { medium = height }
        }
        .task(id: requestedHeight) {
            // While the sheet comes, its text is first laid out far too
            // narrow. A sheet that took that height stays at large: the
            // system doesn't follow it back.
            try? await Task.sleep(for: Motion.layout)
            if !Task.isCancelled { settled = requestedHeight }
        }
        .presentationBackground(Paint.panel)
        .onPreferenceChange(SheetPageHeight.self) { pageHeight = $0 }
        .presentationDetents([detent])
        .presentationDragIndicator(.visible)
    }

    private var detent: PresentationDetent {
        guard let medium, settled > medium else { return .medium }
        return .height(settled)
    }
}

/// A sheet's title. Like the bar's own parts it doesn't grow with the text.
private struct SheetTitle: View {
    let title: Text

    var body: some View {
        Sized(title: title)
            .dynamicTypeSize(.large)
            .accessibilityAddTraits(.isHeader)
    }

    /// It measures itself by the size that's set over it.
    private struct Sized: View {
        let title: Text

        @Environment(\.measures) private var measures

        var body: some View {
            title
                .font(measures.font(.headline))
                .foregroundStyle(Paint.text)
                .lineLimit(1)
        }
    }
}
