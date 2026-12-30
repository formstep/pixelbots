/// A bounded eager group in otherwise lazy history. Its end gives it a
/// stable identity as older history is prepended. The newest group remains
/// the screen's existing, separately laid-out page.
struct ChatPage: Identifiable {
    let rows: ArraySlice<ChatRow>
    let id: ChatAnchor
    var isNewest = false

    /// How many lines of text high one is at most, unless a single row is.
    static let highest = 40

    /// SwiftUI holds the group at the top of the view in its place. So no
    /// group goes on over the row that begins the chat, or what comes before
    /// it later would be put into the group and push what you read down.
    /// `starts` are the rows that began it before older ones came.
    static func all(_ rows: ArraySlice<ChatRow>, starts: Set<String> = []) -> [ChatPage] {
        let rows = rows.flatMap(\.pieces)
        let first = rows.firstIndex { !$0.line.isDay }
        // Bound both row count and estimated layout work. Build backwards
        // so prepending history keeps the existing groups' end identities.
        var pages: [ChatPage] = []
        var end = rows.endIndex
        while end > rows.startIndex {
            var start = end
            var height = 0
            while start > rows.startIndex && end - start < 8 {
                let next = rows[start - 1].leastHeight
                // An oversized row must still make progress on its own.
                guard start == end || height + next <= highest else { break }
                start -= 1
                height += next
                if start == first || starts.contains(rows[start].id) { break }
            }
            pages.append(ChatPage(rows: rows[start..<end], id: .history(rows[end - 1].id)))
            end = start
        }
        return pages.reversed()
    }
}
