/// Whether the paste sheet shows. It comes again when a pairing it began
/// fails over the factory, where nothing else would say so, but never while
/// it's still on its way out.
struct Pasting {
    /// The system sets it too, when you pull the sheet down.
    var isShown = false
    /// Until it's gone from the screen.
    private var isThere = false
    /// Whether it goes because a code was taken.
    private var isTaken = false

    mutating func open() { (isShown, isThere) = (true, true) }

    mutating func take() { (isShown, isTaken) = (false, true) }

    /// A pairing failed, and only the sheet can say so.
    mutating func failed() {
        if !isThere { open() }
    }

    /// The sheet is gone. Gives whether you closed it yourself.
    mutating func wentAway(hasFailed: Bool) -> Bool {
        let wasTaken = isTaken
        (isThere, isTaken) = (false, false)
        if wasTaken, hasFailed { open() }
        return !wasTaken
    }
}
