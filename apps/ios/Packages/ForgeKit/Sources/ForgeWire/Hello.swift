/// What a phone says first (docs/spec-relay.md §5.3).
public struct HelloParams: Codable, Hashable, Sendable {
    /// `forge-ios/1.0.0`
    public var client: String
    /// The version of what a phone and a Mac say to each other.
    public var phone: Int
    /// What pairs it, the first time.
    public var pair: Pairing?

    public init(client: String, phone: Int, pair: Pairing? = nil) {
        (self.client, self.phone, self.pair) = (client, phone, pair)
    }

    public struct Pairing: Codable, Hashable, Sendable {
        /// Of the code the Mac showed.
        public var secret: Secret
        /// What the Mac calls the phone.
        public var name: String
        /// The public half of the key that signs its answers. A phone without
        /// Face ID or Touch ID has none.
        public var answerKey: String?

        public init(secret: Secret, name: String, answerKey: String?) {
            (self.secret, self.name, self.answerKey) = (secret, name, answerKey)
        }
    }
}

/// forged's answer to a phone's hello.
public struct Hello: Decodable, Hashable, Sendable {
    /// The Mac's name.
    public var mac: String
    /// Set if the hello paired the phone.
    public var paired: Paired?
    /// Whether the Mac takes signed answers from phones. It says so to a
    /// phone alone.
    public var signedAnswers: Bool?

    public init(mac: String, paired: Paired? = nil, signedAnswers: Bool? = nil) {
        (self.mac, self.paired, self.signedAnswers) = (mac, paired, signedAnswers)
    }

    public struct Paired: Decodable, Hashable, Sendable {
        /// The phone's number on that Mac.
        public var number: Int
        /// Where the Mac is found at the relay.
        public var door: Secret

        public init(number: Int, door: Secret) {
            (self.number, self.door) = (number, door)
        }
    }
}

/// A text nobody else may see. Printed, logged or in a failed test, it's `…`.
public struct Secret: Hashable, Sendable {
    /// The text itself, for the wire and the Keychain alone.
    public let bare: String

    public init(_ bare: String) {
        self.bare = bare
    }
}

extension Secret: Codable {
    public init(from decoder: any Decoder) throws {
        self.init(try decoder.singleValueContainer().decode(String.self))
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.singleValueContainer()
        try container.encode(bare)
    }
}

extension Secret: CustomStringConvertible, CustomDebugStringConvertible, CustomReflectable {
    public var description: String { "…" }
    public var debugDescription: String { "…" }
    public var customMirror: Mirror { Mirror(self, children: []) }
}
