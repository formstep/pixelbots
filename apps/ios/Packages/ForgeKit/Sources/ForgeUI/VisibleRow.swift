/// The first row of a chat that's in view.
struct VisibleRow: Equatable {
    let id: String
    /// Whether its beginning is above the view.
    var startsAbove = false
}
