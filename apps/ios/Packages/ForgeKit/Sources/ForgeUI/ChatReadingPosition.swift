/// The reading-order inputs that change a previous-message candidate.
/// Text deltas alone do not ask for another search or accessibility focus.
struct ChatReadingPosition: Equatable {
    let rows: [String]
    let yours: Set<String>
    let first: String?
    let startsAbove: Bool
}
