/// `phone.*`: pairing a phone, or another Mac, with this one, and those that
/// are (docs/spec-relay.md §4.5, §5.9). Only the Mac app beside forged asks
/// for any of it. The code and the digits are secrets of the moment: nothing
/// here prints them.

/// For `phone.pair.start`.
public struct PairStartParams: Encodable, Sendable {
    /// The one that's known, if none.
    public var relay: String?
    /// The one that's kept, if none.
    public var pass: String?

    public init(relay: String? = nil, pass: String? = nil) { (self.relay, self.pass) = (relay, pass) }
}

public struct PairStarted: Decodable, Sendable, CustomStringConvertible {
    /// Which one: the other calls name it.
    public var pairing: String
    /// What the phone scans, or gets as text.
    public var code: String

    public var description: String { "PairStarted" }
}

/// For `phone.pair.wait` and `phone.pair.cancel`.
public struct PairParams: Encodable, Sendable {
    public var pairing: String

    public init(pairing: String) { self.pairing = pairing }
}

/// Who asks to be paired.
public struct PairAsks: Decodable, Hashable, Sendable, CustomStringConvertible {
    /// What it calls itself: its own claim.
    public var name: String
    /// What it has to show too.
    public var digits: String

    public init(name: String, digits: String) { (self.name, self.digits) = (name, digits) }

    public var description: String { "PairAsks(name: \(name))" }
}

/// For `phone.pair.confirm`.
public struct PairConfirmParams: Encodable, Sendable {
    public var pairing: String
    public var yes: Bool

    public init(pairing: String, yes: Bool) { (self.pairing, self.yes) = (pairing, yes) }
}

public struct PairConfirmed: Decodable, Sendable {
    /// None: you refused it.
    public var number: Int?
}

/// The paired phones, and how this Mac is reached by them.
public struct PhoneStatus: Decodable, Hashable, Sendable {
    public struct Connection: Decodable, Hashable, Sendable {
        public enum State: String, Sendable, CaseIterable {
            case off, connecting, connected, away
        }
        public var state: Word<State>
        public var sinceMs: Int?
        public var why: String?
    }

    public struct Phone: Decodable, Hashable, Sendable {
        public var number: Int
        /// Its own claim.
        public var name: String
        public var pairedMs: Int
        /// None: it hasn't come in yet.
        public var seenMs: Int?
        public var isHere: Bool
    }

    /// Connections as a phone that didn't prove its key.
    public struct Failed: Decodable, Hashable, Sendable {
        public var number: Int
        public var times: Int
        public var lastMs: Int
    }

    /// What a removal still has to do.
    public struct Unfinished: Decodable, Hashable, Sendable {
        public enum What: String, Sendable, CaseIterable {
            case file, relay, keys
        }
        public var what: Word<What>
        public var number: Int?
        public var why: String?
    }

    /// None: no phone ever was paired.
    public var relay: String?
    public var connection: Connection
    /// When another Mac last took this one's place at the relay.
    public var anotherMacMs: Int?
    public var phones: [Phone]
    public var failed: [Failed]
    public var unfinished: [Unfinished]
}

/// For `phone.remove`.
public struct PhoneNumberParams: Encodable, Sendable {
    public var number: Int

    public init(number: Int) { self.number = number }
}
