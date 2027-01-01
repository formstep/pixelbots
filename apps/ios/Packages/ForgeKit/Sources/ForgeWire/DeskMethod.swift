/// What only the Mac app calls, over the socket of the forged on this Mac.
/// forged takes none of these from a phone (docs/spec-relay.md §5.4), and no
/// link a phone uses has a way to ask: that's `DeskLink`'s.
public enum DeskMethod: String, Sendable, CaseIterable {
    case documentList = "artifact.list"
    case documentGet = "artifact.get"
    case fileList = "file.list"
    case fileGet = "file.get"
    case projectDeletion = "project.deletion"
    case projectDelete = "project.delete"
    case botDeletion = "bot.deletion"
    case botDelete = "bot.delete"
    case memoryList = "memory.list"
    case botAbout = "bot.about"
    case settingsSet = "settings.set"
    case atOnceGet = "settings.bots_at_once.get"
    case atOnceSet = "settings.bots_at_once.set"
    case routineOn = "routine.enable"
    case routineOff = "routine.disable"
    case routinesPause = "routine.pause_all"
    case routinesResume = "routine.resume_all"
    case routineRunNow = "routine.run_now"
    case runResume = "run.resume"
    case cardTakeBack = "card.take_back"
    case workflowPause = "workflow.pause"
    case workflowResume = "workflow.resume"
    case phoneStatus = "phone.status"
    case phonePairStart = "phone.pair.start"
    case phonePairWait = "phone.pair.wait"
    case phonePairConfirm = "phone.pair.confirm"
    case phonePairCancel = "phone.pair.cancel"
    case phoneRemove = "phone.remove"
    case factoryInit = "factory.init"
    case templatePreview = "template.preview"
    case templateInstall = "template.install"
    case secretList = "secret.list"
    case secretSet = "secret.set"
    case secretDelete = "secret.delete"
    case servers = "mcp.servers"
    case serverConnect = "mcp.connect"
    case serverConnectWait = "mcp.connect_wait"
    case serverDisconnect = "mcp.disconnect"
    case proposalGet = "proposal.get"
    case proposalEdit = "proposal.edit"
    case documentPin = "artifact.pin"
    case snapshots = "git.snapshots"
    case gitRestore = "git.restore"
    case workflows = "workflow.list"
    case cardEdit = "card.edit"
    case doctor = "daemon.doctor"
    case status = "daemon.status"

    /// What an answer has to wait for beside forged itself.
    public enum Wait: Sendable {
        case nothing
        /// Somebody with a phone in their hand.
        case aPhone
        /// A service that starts, which forged gives a minute, a repository
        /// that's fetched, or a project's copies, whose work is committed
        /// before they go.
        case aStart
        /// You, signing in in your browser, which forged gives ten.
        case aSignIn
    }

    public var waitsFor: Wait {
        switch self {
        case .phonePairWait, .phonePairConfirm: .aPhone
        case .serverConnect, .templatePreview, .templateInstall, .projectDelete: .aStart
        case .serverConnectWait: .aSignIn
        default: .nothing
        }
    }

    /// Whether it changes something on the Mac.
    public var isWrite: Bool {
        switch self {
        case .settingsSet, .atOnceSet, .routineOn, .routineOff, .routinesPause, .routinesResume,
            .routineRunNow, .runResume, .proposalEdit, .cardTakeBack,
            .workflowPause, .workflowResume, .phonePairStart, .phonePairWait, .phonePairConfirm,
            .phonePairCancel, .phoneRemove, .secretSet, .secretDelete, .serverConnect,
            .serverConnectWait, .serverDisconnect, .factoryInit, .templateInstall,
            .documentPin, .gitRestore, .cardEdit, .projectDelete, .botDelete:
            true
        case .projectDeletion, .botDeletion, .documentList, .documentGet, .fileList, .fileGet, .memoryList,
            .botAbout, .atOnceGet, .proposalGet,
            .phoneStatus, .secretList, .servers, .templatePreview,
            .snapshots, .workflows, .doctor, .status:
            false
        }
    }
}

// MARK: Answers

/// For `approval.resolve`, with all the Mac takes. A phone's is
/// `AnswerParams`, which can't say most of it.
public struct DeskAnswerParams: Codable, Hashable, Sendable {
    public enum Answer: String, Codable, Sendable, CaseIterable {
        /// This one, and yes to what isn't a permission.
        case once
        /// All like it in this run.
        case run
        /// Always for this bot, on this Mac.
        case mac
        /// Always, as a proposal to the bot's `bot.toml`.
        case team
        case deny

        /// Whether it keeps a rule beyond this one call.
        public var keeps: Bool {
            switch self {
            case .run, .mac, .team: true
            case .once, .deny: false
            }
        }
    }

    public var factory: String
    public var id: Int
    public var answer: Answer
    /// The command as you edited it: it runs instead, checked again.
    public var command: String?
    /// With a no: why, or what's missing.
    public var words: String?

    public init(
        factory: String, id: Int, answer: Answer, command: String? = nil, words: String? = nil
    ) {
        (self.factory, self.id, self.answer) = (factory, id, answer)
        (self.command, self.words) = (command, words)
    }
}

/// The text a proposal would write, whole.
public struct ProposalText: Decodable, Hashable, Sendable {
    public var id: Int
    public var file: String
    public var content: String
}

/// For `proposal.edit`: yours in place of the bot's. It still waits for your
/// answer.
public struct ProposalEditParams: Codable, Hashable, Sendable {
    public var factory: String
    public var id: Int
    public var content: String

    public init(factory: String, id: Int, content: String) {
        (self.factory, self.id, self.content) = (factory, id, content)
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

/// For `run.resume`.
public struct OneRunParams: Codable, Hashable, Sendable {
    public var factory: String
    public var run: Int

    public init(factory: String, run: Int) { (self.factory, self.run) = (factory, run) }
}

/// For `routine.enable`, `routine.disable` and `routine.run_now`.
public struct NamedRoutineParams: Codable, Hashable, Sendable {
    public var factory: String
    public var name: String

    public init(factory: String, name: String) {
        (self.factory, self.name) = (factory, name)
    }
}

// MARK: Knowledge

/// A disk document: factory knowledge or one project's reading.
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
    /// Organization only; it grants no file access. Older daemons omit it.
    public var project: String?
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

// MARK: Deleting a project

/// For `project.deletion` and `project.delete`.
public struct ProjectDeleteParams: Codable, Hashable, Sendable {
    public var factory: String
    public var name: String

    public init(factory: String, name: String) {
        (self.factory, self.name) = (factory, name)
    }
}

/// What goes with a project, as forged counts it.
public struct ProjectDeletion: Decodable, Hashable, Sendable {
    public var name: String
    public var cards: Int
    /// Those of them in Ready or later that aren't done.
    public var open: Int
    public var files: Int
}

// MARK: Deleting a bot

/// For `bot.deletion` and `bot.delete`.
public struct BotDeleteParams: Codable, Hashable, Sendable {
    public var factory: String
    public var bot: String

    public init(factory: String, bot: String) {
        (self.factory, self.bot) = (factory, bot)
    }
}

/// What goes with a bot, and what goes on without it.
public struct BotDeletion: Decodable, Hashable, Sendable {
    public var bot: String
    /// Its folder in the factory's repository: `bots/reviewer`.
    public var folder: String
    /// Whether Git's history has something of the folder.
    public var committed: Bool
    /// Whether something in the folder isn't committed, and would be lost.
    public var uncommitted: Bool
    public var memories: Int
    /// Whether Forge's older backups go, as they have words of its memories.
    public var backups: Bool
    /// Its open cards.
    public var cards: Int
    /// The projects that name it.
    public var projects: [String]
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
    public var whose: MemoryWhose
    /// What it was learned from, in its bot's words, if that was kept.
    public var why: String?
    /// Where it was learned: a card (`#84`), or else the chat its run was in.
    public var place: String?
    /// Saved after its run read untrusted content.
    public var tainted: Bool
    /// Whether you once wrote it, or edited it.
    public var byYou: Bool
    public var updatedAtMs: Int
}

/// Which projects a memory is for.
public enum MemoryWhose: Hashable, Sendable {
    case project(String)
    case everyProject
    /// Saved before its project was kept, or a kind this app doesn't know.
    case notKnown
}

extension MemoryWhose: Decodable {
    private enum Keys: String, CodingKey { case project }

    public init(from decoder: any Decoder) throws {
        if let its = try? decoder.container(keyedBy: Keys.self),
            let project = try its.decodeIfPresent(String.self, forKey: .project)
        {
            self = .project(project)
        } else {
            let word = try? decoder.singleValueContainer().decode(String.self)
            self = word == "every_project" ? .everyProject : .notKnown
        }
    }
}

/// A memory that went, as it was, and when, how and why it did.
public struct GoneMemory: Decodable, Hashable, Sendable {
    public struct Gone: Decodable, Hashable, Sendable {
        public enum How: String, Sendable, CaseIterable {
            case replaced, dropped, deleted
            case madeRoom = "made_room"
            case earlierBot = "earlier_bot"
        }

        public var atMs: Int
        public var how: Word<How>
        public var why: String?
        public var place: String?
        /// The text that stands in its place now, if one does.
        public var now: String?
    }

    public var memory: MemoryInfo
    public var gone: Gone
}

public struct MemoryList: Decodable, Hashable, Sendable {
    public var memories: [MemoryInfo]
    /// Those that went in the last 30 days, the last gone first.
    public var gone: [GoneMemory]
    /// How many the bot keeps, of the most it may.
    public var count: Int
    public var max: Int
}

/// For `memory.list` and `bot.about`.
public struct MemoriesParams: Codable, Hashable, Sendable {
    public var factory: String
    public var bot: String

    public init(factory: String, bot: String) {
        (self.factory, self.bot) = (factory, bot)
    }
}
