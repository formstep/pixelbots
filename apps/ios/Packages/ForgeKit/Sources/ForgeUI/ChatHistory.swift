import SwiftUI

/// Every group, including the eager newest page, has an explicit identity
/// known to the outer LazyVStack before its rows exist. Visiting a group
/// first lets the second, measured move resolve a row inside it.
struct ChatHistory<Row: View, Newest: View>: View {
    let pages: [ChatPage]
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
            .id(page.id)
        }
    }
}
