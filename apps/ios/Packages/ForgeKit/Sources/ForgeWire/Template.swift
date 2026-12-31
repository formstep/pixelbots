// A template from somebody else, looked at and then installed, as
// crates/forge-proto/src/templates.rs has them. Only the Mac app asks for
// these. Everything in one is text from outside.

/// For `template.preview`.
public struct LookParams: Codable, Hashable, Sendable {
    public var factory: String
    /// `https://…`, or a repository on this Mac.
    public var url: String
    /// The template's folder in it; its top if empty.
    public var folder: String
    /// A branch, tag or commit; the repository's own branch if none.
    public var at: String?
    /// The `bot.toml`s you narrowed, by bot.
    public var narrowed: [String: String]

    public init(
        factory: String, url: String, folder: String, at: String?, narrowed: [String: String] = [:]
    ) {
        (self.factory, self.url, self.folder) = (factory, url, folder)
        (self.at, self.narrowed) = (at, narrowed)
    }
}

/// All that installing it would write.
public struct Template: Decodable, Hashable, Sendable {
    public struct Bot: Decodable, Hashable, Sendable, Identifiable {
        public var id: String
        public var name: String
        public var description: String
        /// Its `[permissions]`, as they'd be in force.
        public var permissions: String
        /// The template's own, if you narrowed them.
        public var narrowedFrom: String?
        /// What you allowed a bot of that name on this Mac before, which
        /// this one would have too.
        public var grants: [String]
        /// How many memories an earlier bot of that name left, which go as
        /// this one is added.
        public var memories: Int?
    }

    public struct Service: Decodable, Hashable, Sendable {
        public var server: String
        public var inFactory: Bool
    }

    public struct File: Decodable, Hashable, Sendable {
        public var path: String
        public var text: String
    }

    public var name: String
    public var author: String
    public var version: String
    public var description: String
    public var url: String
    public var folder: String
    public var commit: String
    /// What says that the files installed are those you saw.
    public var digest: String
    public var bots: [Bot]
    public var skills: [String]
    public var routines: [String]
    public var mcp: [Service]
    public var files: [File]
    /// Why it can't be installed as it is.
    public var refused: [String]

    /// A bot's `bot.toml`, as it would be installed.
    public func rules(of bot: String) -> String? {
        files.first { $0.path == "bots/\(bot)/bot.toml" }?.text
    }

    /// The ones you narrowed, by bot.
    public var narrowed: [String: String] {
        bots.reduce(into: [:]) { all, bot in
            if bot.narrowedFrom != nil { all[bot.id] = rules(of: bot.id) }
        }
    }
}

/// For `template.install`: what the look at it said, and nothing else.
public struct InstallParams: Codable, Hashable, Sendable {
    public var factory: String
    public var url: String
    public var folder: String
    public var commit: String
    public var digest: String
    public var narrowed: [String: String]

    public init(factory: String, _ seen: Template) {
        self.factory = factory
        (url, folder, commit) = (seen.url, seen.folder, seen.commit)
        (digest, narrowed) = (seen.digest, seen.narrowed)
    }
}

public struct InstalledTemplate: Decodable, Hashable, Sendable {
    public var name: String
    /// Its routines, which are off until you switch each on.
    public var switchedOff: [String]
}
