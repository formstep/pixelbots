import ForgeWire

/// How one connection to a Mac is made. When to make the next is
/// `LastingLink`'s.
public protocol Connector: Sendable {
    /// Makes a connection, stays with it until it ends, and gives how it did.
    /// `open` gets the Mac's hello and the calls over it, `take` what the Mac
    /// sends without being asked. Cancelling the task ends it.
    func connect(
        open: @escaping @Sendable (Hello, Calls) -> Void,
        take: @escaping @Sendable (Note) -> Void
    ) async -> Ending
}

/// How a connection ended, as far as the next one depends on it
/// (docs/spec-ios.md §10.1).
public enum Ending: Hashable, Sendable {
    /// The Mac has a new connection to the relay.
    case again
    /// The relay was never reached.
    case unreached
    /// The relay was reached, and it ended without a reason you'd be told.
    case lost
    /// For a reason that's told as it is.
    case known(Why)
}
