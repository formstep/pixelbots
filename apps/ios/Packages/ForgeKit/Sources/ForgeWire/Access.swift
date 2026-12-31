// What bots get at with your keys: the secrets their commands are given and
// the services (MCP servers) they use, as crates/forge-proto/src/secrets.rs
// and mcp.rs have them. Only the Mac app asks for these.

/// A secret the factory's files name. No reply says its value.
public struct SecretInfo: Decodable, Hashable, Sendable {
    /// A bot whose commands are given it.
    public struct Use: Decodable, Hashable, Sendable {
        public var bot: String
        /// Exact words, or a prefix that ends in `…`.
        public var commands: [String]
    }

    public var name: String
    /// Whether this Mac has a value for it.
    public var set: Bool
    /// `keychain`, or `file` for a daemon with a home of its own.
    public var store: String
    public var usedBy: [Use]
    public var lastUsedMs: Int?
}

/// For `secret.delete`.
public struct SecretParams: Codable, Hashable, Sendable {
    public var factory: String
    public var name: String

    public init(factory: String, name: String) {
        (self.factory, self.name) = (factory, name)
    }
}

/// For `secret.set`. It never says the value, however it's printed.
public struct SecretSetParams: Encodable, Sendable, CustomStringConvertible, CustomReflectable {
    public let factory: String
    public let name: String
    private let value: String

    public init(factory: String, name: String, value: String) {
        (self.factory, self.name, self.value) = (factory, name, value)
    }

    public var description: String { "a value for \(name)" }
    public var customMirror: Mirror { Mirror(self, children: ["name": name]) }
}

/// A server in `mcp/servers.toml`, and how it is now.
public struct ServerInfo: Decodable, Hashable, Sendable {
    /// What connecting gives it.
    public enum Connect: Hashable, Sendable {
        /// It lets forged in as it is.
        case nothing
        /// A sign-in in your browser.
        case signIn
        /// A remote server's token.
        case token
        /// A local server's variables, by name.
        case values([String])
        /// One this app doesn't know.
        case other(String)
    }

    public var id: String
    /// Its command line, or its address.
    public var reach: String
    public var running: Bool
    /// How many tools it listed last.
    public var tools: Int?
    /// Why it last failed, since it last worked.
    public var lastError: String?
    public var connect: Connect
    public var connected: Bool
}

extension ServerInfo.Connect: Decodable {
    private enum Keys: String, CodingKey { case kind, names }

    public init(from decoder: any Decoder) throws {
        let its = try decoder.container(keyedBy: Keys.self)
        self =
            switch try its.decode(String.self, forKey: .kind) {
            case "nothing": .nothing
            case "sign_in": .signIn
            case "token": .token
            case "values": .values(try its.decode([String].self, forKey: .names))
            case let other: .other(other)
            }
    }
}

/// For `mcp.connect_wait` and `mcp.disconnect`.
public struct ServerParams: Codable, Hashable, Sendable {
    public var factory: String
    public var server: String

    public init(factory: String, server: String) {
        (self.factory, self.server) = (factory, server)
    }
}

/// For `mcp.connect`: `token` for a token, or each variable it needs; none
/// for a sign-in. It never says the values, however it's printed.
public struct ConnectParams: Encodable, Sendable, CustomStringConvertible, CustomReflectable {
    public let factory: String
    public let server: String
    private let values: [String: String]

    public init(factory: String, server: String, values: [String: String] = [:]) {
        (self.factory, self.server, self.values) = (factory, server, values)
    }

    public var description: String { "what \(server) needs" }
    public var customMirror: Mirror { Mirror(self, children: ["server": server]) }
}

public struct Connecting: Decodable, Hashable, Sendable {
    /// The page to sign in on, for a sign-in.
    public var signIn: String?
}
