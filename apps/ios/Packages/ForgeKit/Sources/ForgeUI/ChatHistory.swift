import SwiftUI

/// Every group, including the eager newest page, has an explicit identity
/// known to the outer LazyVStack before its rows exist. Visiting a group
/// first lets the second, measured move resolve a row inside it.
struct ChatHistory<Row: View, Newest: View>: View {
    let pages: [ChatPage]
    /// Where a group stands on the screen. None once it's gone.
    let measures: (ChatAnchor, CGRect?) -> Void
    @ViewBuilder let row: (ChatRow) -> Row
    @ViewBuilder let newest: Newest

    var body: some View {
        ForEach(pages) { page in
            VStack(alignment: .leading, spacing: 0) {
                if page.isNewest {
                    newest
                } else {
                    ForEach(page.rows, content: row)
                }
            }
            .scrollTargetLayout()
            .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: {
                measures(page.id, $0)
            }
            .onDisappear { measures(page.id, nil) }
            .id(page.id)
        }
    }
}
