import ForgeWire

/// What the Mac app says before it deletes a project, or why it doesn't.
public enum Deletion: Hashable, Sendable {
    case goes(ProjectDeletion)
    /// Why it can't be. Nothing was tried.
    case refused(project: String, why: String)
    /// What went wrong after your yes.
    case failed(String)
    /// You said yes, and no answer came: it may be gone or not.
    case unknown(project: String)

    public var title: String {
        switch self {
        case .goes(let what): "Delete \(inALine(what.name))?"
        case .refused(let project, _): "Can't delete \(inALine(project))"
        case .failed: "That didn't work"
        case .unknown: "Not known yet"
        }
    }

    /// The same as `forge project delete` asks.
    public var words: String {
        switch self {
        case .goes(let what):
            "This can't be undone. \(Self.counted(what)), its chat and its memories go. So do Forge's older "
                + "backups of this factory, with all its projects; a new one is made without this project. "
                + "The folder on this Mac, its branches and the bots stay."
        case .refused(_, let why), .failed(let why): flowing(why)
        case .unknown(let project):
            "Forge didn't answer, so \(inALine(project)) may be deleted or not. "
                + "If it's still in the list in a few minutes, try again."
        }
    }

    /// `12 cards (3 open), 2 files`
    private static func counted(_ what: ProjectDeletion) -> String {
        let of = { (count: Int, one: String) in "\(count) \(one)\(count == 1 ? "" : "s")" }
        let open = what.open == 0 ? "" : " (\(what.open) open)"
        return "\(of(what.cards, "card"))\(open), \(of(what.files, "file"))"
    }
}

extension RpcError {
    /// Why a project can't be deleted, and what to do about it in the Mac
    /// app: forged's own words name a command. None for a reason this app
    /// doesn't know, which forged's words then say.
    public var whyAProjectStays: String? {
        guard case .known(let reason)? = inTheWay else { return nil }
        return switch reason {
        case .main: "It's the main project, which takes the work that names no other."
        case .run: "A bot still works in it. Let it end first, or stop it."
        case .workflow: "A workflow still goes on in it. Let it end first."
        case .comesIn:
            card.map {
                "The work of card #\($0) is coming in. Let that end first, or take your yes back on the card."
            }
        case .asks: "Something in it waits for your answer. Give it first, under \"Waiting for you\"."
        case .uncommitted:
            card.map {
                "Card #\($0) has work that can't be committed, and it would be lost. The card says why. "
                    + "Ask its bot there to put that right, then try again."
            }
        }
    }
}
