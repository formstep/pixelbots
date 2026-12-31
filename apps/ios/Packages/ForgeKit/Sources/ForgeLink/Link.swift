import ForgeWire
import struct Foundation.Data

/// The way to a Mac (docs/spec-ios.md §8.3): the relay's is `LastingLink`,
/// and the made-up factory has its own.
public protocol Link: Sendable {
    /// Both streams are for one reader.
    var states: AsyncStream<LinkState> { get }
    var notes: AsyncStream<Note> { get }
    /// Whether anything can be written by it. Where it can't, no screen
    /// offers to.
    var canSend: Bool { get }
    /// Whether the Mac does a write once, by its `request_id`, however often
    /// it's sent (docs/spec-relay.md §5.5). Only then does one whose answer
    /// was lost go again by itself.
    var writesOnce: Bool { get }
    /// How it brings the answers a phone may give.
    var answerMeans: AnswerMeans { get }
    /// Gives the result in JSON, not byte for byte as the Mac sent it. Throws
    /// a `LinkError`.
    func call(_ method: Method, _ params: Data) async throws -> Data
    /// Connects now, and again by itself whenever the connection ends for a
    /// reason that doesn't stop it.
    func connect()
    func close()
}

extension Link {
    public var writesOnce: Bool { false }
    public var answerMeans: AnswerMeans { .none }

    /// Throws a `LinkError`.
    public func call<P: Encodable & Sendable, R: Decodable & Sendable>(
        _ method: Method, _ params: P
    ) async throws -> R {
        let result: Data = try await call(method, Wire.encode(params))
        do {
            return try Wire.decode(R.self, from: result)
        } catch {
            throw LinkError.unreadable
        }
    }
}

/// A link to the forged on this Mac, which takes more than a phone may ask.
public protocol DeskLink: Link {
    /// As `call` for the methods both have.
    func call(_ method: DeskMethod, _ params: Data) async throws -> Data
}

extension DeskLink {
    /// Throws a `LinkError`.
    public func call<P: Encodable & Sendable, R: Decodable & Sendable>(
        _ method: DeskMethod, _ params: P
    ) async throws -> R {
        let result: Data = try await call(method, Wire.encode(params))
        do {
            return try Wire.decode(R.self, from: result)
        } catch {
            throw LinkError.unreadable
        }
    }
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
    /// Not known yet, and it's tried again.
    case unknown

    /// Whether the app doesn't go on by itself after it.
    public var stops: Bool {
        switch self {
        case .notLetIn, .wrongMac, .update: true
        case .macAway, .relayAway, .offline, .tooMany, .left, .unknown: false
        }
    }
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
    /// Nothing was sent.
    case notConnected
    /// The connection ended before the answer: the Mac may have done it.
    case cut
    /// It's longer than the connection takes, and wasn't sent.
    case tooLong
}
