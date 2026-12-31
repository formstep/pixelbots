// A new factory and its first bots, as crates/forge-proto has them. Only the
// Mac app asks for these.

/// A folder on the Mac, and what a factory calls it.
public struct NewFolder: Codable, Hashable, Sendable {
    public var name: String
    public var path: String

    public init(name: String, path: String) { (self.name, self.path) = (name, path) }
}

/// For `factory.init`.
public struct NewFactoryParams: Codable, Hashable, Sendable {
    /// An empty or new folder.
    public var path: String
    public var id: String
    public var name: String
    /// Your code, which its first project works in.
    public var folder: NewFolder?

    public init(path: String, id: String, name: String, folder: NewFolder?) {
        (self.path, self.id, self.name, self.folder) = (path, id, name, folder)
    }
}

/// For `starter.suggest`.
public struct SuggestParams: Codable, Hashable, Sendable {
    public var factory: String
    /// You said yes to Forge reading your project's folder.
    public var read: Bool
    /// What you said the bots should help with.
    public var answer: String
    /// The `bot.toml`s you narrowed, by bot.
    public var narrowed: [String: String]

    public init(factory: String, read: Bool, answer: String, narrowed: [String: String] = [:]) {
        (self.factory, self.read, self.answer) = (factory, read, answer)
        self.narrowed = narrowed
    }
}

public struct Suggestions: Decodable, Hashable, Sendable {
    /// The folder Forge reads if you say yes.
    public var folder: String?
    /// What it read there, in Forge's words.
    public var found: String?
    /// Why it read nothing, though you said yes.
    public var unread: String?
    public var bots: [SuggestedBot]
}

public struct SuggestedBot: Decodable, Hashable, Sendable {
    public var id: String
    public var name: String
    public var job: String
    /// What it may do, in words.
    public var permissions: String
    /// Its `bot.toml` as it comes with Forge.
    public var botToml: String
    public var ticked: Bool
    /// Why it isn't ticked.
    public var why: String?
    /// Why what you narrowed isn't taken.
    public var refused: [String]?
}

/// For `starter.add`.
public struct AddBotsParams: Codable, Hashable, Sendable {
    public var factory: String
    public var bots: [String]
    /// The `bot.toml`s you narrowed, by bot.
    public var narrowed: [String: String]

    public init(factory: String, bots: [String], narrowed: [String: String] = [:]) {
        (self.factory, self.bots, self.narrowed) = (factory, bots, narrowed)
    }
}

public struct AddedBots: Decodable, Hashable, Sendable {
    public var bots: [String]
}
