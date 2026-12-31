import ForgeWire

/// What the Mac app says before it deletes a project, or why it doesn't.
public enum Deletion: Hashable, Sendable {
    case goes(ProjectDeletion)
    /// Why it can't be, or what went wrong.
    case refused(String)

    public var title: String {
        switch self {
        case .goes(let what): "Delete \(inALine(what.name))?"
        case .refused: "That didn't work"
        }
    }

    /// The same as `forge project delete` asks.
    public var words: String {
        switch self {
        case .goes(let what):
            "This can't be undone. \(Self.counted(what)), its chat and its memories go, and so do Forge's "
                + "older copies of its database. The folder on this Mac, its branches and the bots stay."
        case .refused(let why): flowing(why)
        }
    }

    /// `12 cards (3 open), 2 files`
    private static func counted(_ what: ProjectDeletion) -> String {
        let of = { (count: Int, one: String) in "\(count) \(one)\(count == 1 ? "" : "s")" }
        let open = what.open == 0 ? "" : " (\(what.open) open)"
        return "\(of(what.cards, "card"))\(open), \(of(what.files, "file"))"
    }
}
