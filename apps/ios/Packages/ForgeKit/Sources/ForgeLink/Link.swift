import ForgeWire

/// The way to a Mac (docs/spec-ios.md §8.3). The relay's comes with
/// milestone I6; until then the made-up factory is behind it.
public protocol Link: Sendable {
    /// Both streams are for one reader.
    var states: AsyncStream<LinkState> { get }
    var notes: AsyncStream<Note> { get }
    /// Throws a `LinkError`.
    func call<P: Encodable & Sendable, R: Decodable & Sendable>(
        _ method: Method, _ params: P
    ) async throws -> R
    func connect()
    func close()
}

public enum LinkState: Hashable, Sendable {
    case connecting
    case open(Hello)
    case closed(Why)
}

/// Why there's no connection (docs/spec-ios.md §10.1).
public enum Why: Hashable, Sendable {
    public enum Side: Hashable, Sendable {
        case app, mac
    }

    case macAway
    case relayAway
    case offline
    case tooMany
    case notLetIn
    case wrongMac
    /// Which end is too old, and forged's words for it.
    case update(Side, words: String)
    /// The app closed it.
    case left
}

public enum Note: Hashable, Sendable {
    case event(EventRecord)
    case delta(RunDelta)
}

public enum LinkError: Error, Hashable, Sendable {
    /// forged said no, in its own words.
    case refused(RpcError)
    /// The answer didn't come in time.
    case noAnswer
    /// The answer came, and this app can't read it: the Mac may be newer.
    case unreadable
    case notConnected
}
