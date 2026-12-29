/// The rows of a chat from the top down. It changes with the messages, never
/// with where you've scrolled to.
struct ChatOrder: Equatable {
    var rows: [String] = []
    /// Those you wrote.
    var yours: Set<String> = []
    /// The group each row is laid out in. What a card asks for has none.
    var groups: [String: ChatAnchor] = [:]
    /// The first there is under the day over it, which moves up when older
    /// ones come.
    var began: String?
}

extension ChatOrder {
    /// `description` is what the card asks for, where that's yours.
    init(_ pages: [ChatPage], description: String?) {
        self.init(rows: [description].compactMap(\.self), yours: Set([description].compactMap(\.self)))
        for page in pages {
            for row in page.rows {
                rows.append(row.id)
                groups[row.id] = page.id
                if began == nil, !row.line.isDay { began = row.id }
                if case .yours = row.line { yours.insert(row.id) }
            }
        }
    }
}
