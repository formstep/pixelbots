/// Something to do that a view hands down in the environment. SwiftUI can't
/// compare closures, so each time that view is drawn its closure would count as
/// a new one, and whoever reads it, the prompt among them, would be drawn again.
/// Any two of these count as the same: what one does may reach only what the
/// view that hands it down keeps (`@State`), which is the same for both. It's
/// read as this: a value that takes the closure out is compared as a closure.
struct Handed<Does>: Equatable {
    let does: Does

    static func == (_: Self, _: Self) -> Bool { true }
}
