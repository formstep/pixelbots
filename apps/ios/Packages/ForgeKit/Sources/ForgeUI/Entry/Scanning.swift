/// Whether the scanner shows. It comes again when a pairing it began fails
/// over the factory, where nothing else would say so, but never while it's
/// still on its way out.
struct Scanning {
    /// The system sets it too, when you close the scanner.
    var isShown = false
    /// The code that was taken, a secret, for as long as the scanner may
    /// come again: it isn't to take that one by itself.
    private(set) var tried: String?
    /// Until it's gone from the screen.
    private var isThere = false
    /// Whether it goes because a code was taken.
    private var isTaken = false

    /// You asked for it, so it takes any code.
    mutating func open() {
        tried = nil
        show()
    }

    mutating func take(_ code: String) { (isShown, isTaken, tried) = (false, true, code) }

    /// A pairing failed, and only the scanner can say so.
    mutating func failed() {
        if !isThere { show() }
    }

    /// A pairing is over, and the scanner has nothing to say of it.
    mutating func forget() { tried = nil }

    /// The scanner is gone. Gives whether you closed it yourself.
    mutating func wentAway(hasFailed: Bool) -> Bool {
        let wasTaken = isTaken
        (isThere, isTaken) = (false, false)
        if !wasTaken { tried = nil }
        if wasTaken, hasFailed { show() }
        return !wasTaken
    }

    private mutating func show() { (isShown, isThere) = (true, true) }
}
