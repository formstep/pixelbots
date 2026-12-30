/// The rows of a chat from the top down. It changes with the messages, never
/// with where you've scrolled to.
struct ChatOrder: Equatable {
    var rows: [String] = []
    /// Those that begin what you wrote.
    var yours: Set<String> = []
    /// Those that go on with the message over them, as a long one has several.
    var later: Set<String> = []
    /// The group each row is laid out in. What a card asks for has none.
    var groups: [String: ChatAnchor] = [:]
    /// The first there is under the day over it, which moves up when older
    /// ones come.
    var began: String?
}

extension ChatOrder {
    /// `description` are the rows of what the card asks for, whoever wrote it.
    init(_ pages: [ChatPage], description: [String], isYours: Bool) {
        self.init(
            rows: description, yours: isYours ? Set(description.prefix(1)) : [],
            later: Set(description.dropFirst()))
        for page in pages {
            for row in page.rows {
                rows.append(row.id)
                groups[row.id] = page.id
                if began == nil, !row.line.isDay { began = row.id }
                if !row.isFirst { later.insert(row.id) }
                if row.isFirst, row.line.isYours { yours.insert(row.id) }
            }
        }
    }
}
