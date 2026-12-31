/// What only the Mac app calls, over the socket of the forged on this Mac.
/// forged takes none of these from a phone (docs/spec-relay.md §5.4), and no
/// link a phone uses has a way to ask: that's `DeskLink`'s.
public enum DeskMethod: String, Sendable, CaseIterable {
    case documentList = "artifact.list"
    case documentGet = "artifact.get"
    case fileList = "file.list"
    case fileGet = "file.get"
    case memoryList = "memory.list"
    case settingsSet = "settings.set"
    case atOnceGet = "settings.bots_at_once.get"
    case atOnceSet = "settings.bots_at_once.set"
    case routineOn = "routine.enable"
    case routineOff = "routine.disable"
    case routinesPause = "routine.pause_all"
    case routinesResume = "routine.resume_all"

    /// Whether it changes something on the Mac.
    public var isWrite: Bool {
        switch self {
        case .settingsSet, .atOnceSet, .routineOn, .routineOff, .routinesPause, .routinesResume:
            true
        case .documentList, .documentGet, .fileList, .fileGet, .memoryList, .atOnceGet: false
        }
    }
}

// MARK: Settings

/// How many of a factory's bots work at once on this Mac.
public struct AtOnce: Decodable, Hashable, Sendable {
    /// The number that holds now.
    public var runs: Int
    /// The highest you can set; the lowest is 1.
    public var most: Int
    /// Why the number kept on this Mac isn't the one that holds.
    public var problem: String?
}

/// For `settings.bots_at_once.set`.
public struct AtOnceParams: Codable, Hashable, Sendable {
    public var factory: String
    public var runs: Int

    public init(factory: String, runs: Int) {
        (self.factory, self.runs) = (factory, runs)
    }
}

/// For `routine.enable` and `routine.disable`.
public struct NamedRoutineParams: Codable, Hashable, Sendable {
    public var factory: String
    public var name: String

    public init(factory: String, name: String) {
        (self.factory, self.name) = (factory, name)
    }
}

// MARK: Knowledge

/// A document all projects share.
public struct DocumentInfo: Decodable, Hashable, Sendable {
    public enum Kind: String, Sendable, CaseIterable {
        case glossary, decision, brief, product, design
    }

    public var id: Int
    public var kind: Word<Kind>
    public var title: String
    /// `knowledge/GLOSSARY.md`, to show.
    public var path: String
    public var pinned: Bool
    /// Who last committed it, and when; nobody yet if it isn't committed.
    public var by: String?
    public var atMs: Int?
}

public struct DocumentDetail: Decodable, Hashable, Sendable {
    public var artifact: DocumentInfo
    public var text: String
}

/// For `artifact.get`.
public struct DocumentParams: Codable, Hashable, Sendable {
    public var factory: String
    public var id: Int

    public init(factory: String, id: Int) {
        (self.factory, self.id) = (factory, id)
    }
}

// MARK: A project's files

public struct FileInfo: Decodable, Hashable, Sendable {
    /// Its number in the factory, never given to another file.
    public var number: Int
    public var project: String
    public var name: String
    /// You sent it: no bot changes it.
    public var yours: Bool
    public var newest: FileVersion
}

public struct FileVersion: Decodable, Hashable, Sendable {
    /// From 1, in its file.
    public var version: Int
    public var bytes: Int
    /// Written after its run read untrusted content.
    public var tainted: Bool
    public var atMs: Int
    /// The bot that wrote it; none for you.
    public var by: String?
    /// The card it worked on.
    public var card: Int?
}

public struct FileDetail: Decodable, Hashable, Sendable {
    public var file: FileInfo
    /// The one `text` is of.
    public var shown: FileVersion
    public var text: String
    /// The newest first.
    public var versions: [FileVersion]
}

/// For `file.list`.
public struct FilesParams: Codable, Hashable, Sendable {
    public var factory: String
    public var project: String

    public init(factory: String, project: String) {
        (self.factory, self.project) = (factory, project)
    }
}

/// For `file.get`.
public struct FileParams: Codable, Hashable, Sendable {
    public var factory: String
    public var project: String
    public var name: String
    /// An older one; without it, the newest.
    public var version: Int?

    public init(factory: String, project: String, name: String, version: Int? = nil) {
        (self.factory, self.project, self.name, self.version) = (factory, project, name, version)
    }
}

// MARK: What a bot remembers

public struct MemoryInfo: Decodable, Hashable, Sendable {
    public var id: Int
    public var text: String
    public var tags: [String]
    /// Saved after its run read untrusted content.
    public var tainted: Bool
    /// Whether you once wrote it, or edited it.
    public var byYou: Bool
    public var updatedAtMs: Int
}

public struct MemoryList: Decodable, Hashable, Sendable {
    public var memories: [MemoryInfo]
    /// How many the bot keeps, of the most it may.
    public var count: Int
    public var max: Int
}

/// For `memory.list`.
public struct MemoriesParams: Codable, Hashable, Sendable {
    public var factory: String
    public var bot: String

    public init(factory: String, bot: String) {
        (self.factory, self.bot) = (factory, bot)
    }
}
