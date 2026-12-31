/// What comes after a connection that ended: when the next one is tried, and
/// what's said meanwhile (the table of docs/spec-ios.md §10.1).
struct Tries {
    enum Next: Hashable {
        case atOnce
        case after(Duration)
        /// Only when somebody asks for it.
        case whenAsked
    }

    private let patience: Patience
    /// How many of the waits were used.
    private var waited = 0
    /// How many in a row never reached the relay.
    private var unreached = 0
    /// Whether the last one ended with `again`.
    private var wasAgain = false
    /// Whether the one that's there has opened.
    private var isOpen = false
    /// Whether the Mac didn't let it in, isn't the Mac, or doesn't fit. Until
    /// a connection opens, nothing is tried by itself.
    private(set) var isStopped = false

    init(_ patience: Patience) { self.patience = patience }

    /// The waits begin with the shortest again.
    mutating func startOver() { waited = 0 }

    mutating func begins() { isOpen = false }

    mutating func opened() { (isOpen, isStopped) = (true, false) }

    /// The connection has been open for `patience.steady`.
    mutating func lasted() { (waited, wasAgain) = (0, false) }

    mutating func ended(_ ending: Ending) -> (why: Why, next: Next) {
        // A relay that says it over and over isn't asked without a pause.
        let isAtOnce = ending == .again && !wasAgain && !isStopped
        wasAgain = ending == .again
        unreached = ending == .unreached ? unreached + 1 : 0
        let why = why(ending, isAtOnce: isAtOnce)
        if why.stops { isStopped = true }
        if isStopped { return (why, .whenAsked) }
        if isAtOnce { return (why, .atOnce) }
        if why == .tooMany { return (why, .after(patience.tooMany)) }
        return (why, .after(wait()))
    }

    private func why(_ ending: Ending, isAtOnce: Bool) -> Why {
        switch ending {
        case .known(let why): why
        case .again: isAtOnce ? .unknown : .macAway
        // One miss says little, unless somebody asked for this one try.
        case .unreached: unreached > 1 || isStopped ? .relayAway : .unknown
        // The relay was there, so it's the Mac that isn't had. An open one
        // may as well have lost the relay or the network: the next try tells.
        case .lost: isOpen ? .unknown : .macAway
        }
    }

    private mutating func wait() -> Duration {
        defer { waited += 1 }
        return patience.waits[min(waited, patience.waits.count - 1)]
    }
}
