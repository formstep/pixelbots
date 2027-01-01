// How this Mac's Forge is, what git saved before a command threw it away,
// and which way a card goes, as crates/forge-proto/src/methods.rs, git.rs,
// board.rs and workflows.rs have them. Only the Mac app asks for these.

/// One line of `pixelbots doctor`.
public struct Check: Decodable, Hashable, Sendable {
    public enum Status: String, Sendable, CaseIterable {
        case ok, warn, fail
    }

    public var name: String
    public var status: Word<Status>
    /// What it found, and what to do about it.
    public var detail: String
}

/// The forged that answers.
public struct DaemonStatus: Decodable, Hashable, Sendable {
    public var version: String
    public var `protocol`: Int
    public var startedAtMs: Int
    public var dataDir: String
    public var activeRuns: Int
}

/// Files as git had them before a command that throws work away.
public struct SnapshotInfo: Decodable, Hashable, Sendable {
    public enum Kind: String, Sendable, CaseIterable {
        case clean, restore
        case resetHard = "reset_hard"
        case discardChanges = "discard_changes"
        case forcePush = "force_push"
        case deleteBranch = "delete_branch"
        case dropStash = "drop_stash"
        case dropReflog = "drop_reflog"
        case deleteRef = "delete_ref"
    }

    public var id: Int
    public var kind: Word<Kind>
    /// The command it was saved before.
    public var command: String
    /// The folder it's of.
    public var repo: String
    public var branch: String?
    /// The run whose command it was; none for yours.
    public var run: Int?
    public var createdAtMs: Int
    public var restored: Bool
}

/// For `git.restore`.
public struct RestoreParams: Codable, Hashable, Sendable {
    public var factory: String
    public var id: Int

    public init(factory: String, id: Int) { (self.factory, self.id) = (factory, id) }
}

/// For `artifact.pin`.
public struct PinParams: Codable, Hashable, Sendable {
    public var factory: String
    public var id: Int
    public var pinned: Bool

    public init(factory: String, id: Int, pinned: Bool) {
        (self.factory, self.id, self.pinned) = (factory, id, pinned)
    }
}

/// One of the factory's workflows.
public struct WorkflowInfo: Decodable, Hashable, Sendable {
    public var id: String
    /// What starts it: `card`, `incident` or `none`.
    public var input: String
    /// Its steps, in order.
    public var steps: [String]
}

/// For `card.edit`, of which the app changes one thing: the workflow a card
/// goes through, or none, which is the factory's own way.
public struct CardWorkflowParams: Encodable, Hashable, Sendable {
    public var factory: String
    public var number: Int
    /// The card as you saw it; forged refuses one that changed since.
    public var version: Int
    public var workflow: String?

    public init(factory: String, number: Int, version: Int, workflow: String?) {
        (self.factory, self.number, self.version, self.workflow) = (factory, number, version, workflow)
    }

    private enum CodingKeys: CodingKey { case factory, number, version, workflow }

    public func encode(to encoder: any Encoder) throws {
        var its = encoder.container(keyedBy: CodingKeys.self)
        try its.encode(factory, forKey: .factory)
        try its.encode(number, forKey: .number)
        try its.encode(version, forKey: .version)
        if let workflow { try its.encode(["to": workflow], forKey: .workflow) } else {
            try its.encode("clear", forKey: .workflow)
        }
    }
}
