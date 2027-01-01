import ForgeWire

/// What you can delete in the Mac app, by name.
public enum Deletable: Hashable, Sendable {
    case project(String)
    case bot(String)

    public var name: String {
        switch self {
        case .project(let name), .bot(let name): name
        }
    }
}

/// What the Mac app says before it deletes a project or a bot, or why it
/// doesn't.
public enum Deletion: Hashable, Sendable {
    case project(ProjectDeletion)
    case bot(BotDeletion)
    /// Why it can't be. Nothing was tried.
    case refused(Deletable, why: String)
    /// The known groups keep their line breaks; their names are marked below.
    case referenced(String, RpcError.References)
    /// What went wrong after your yes.
    case failed(String)
    /// You said yes, and no answer came: it may be gone or not.
    case unknown(Deletable)

    /// What your yes to it deletes, if there's something to say yes to.
    public var goes: Deletable? {
        switch self {
        case .project(let what): .project(what.name)
        case .bot(let what): .bot(what.bot)
        case .refused, .referenced, .failed, .unknown: nil
        }
    }

    public var title: String {
        switch self {
        case .project(let what): "Delete \(inALine(what.name))?"
        case .bot(let what): "Delete \(inALine(what.bot))?"
        case .refused(let it, _): "Can't delete \(inALine(it.name))"
        case .referenced(let bot, _): "Can't delete \(inALine(bot))"
        case .failed: "That didn't work"
        case .unknown: "Not known yet"
        }
    }

    /// The same as `pixelbots project delete` and `pixelbots bot delete` ask.
    public var words: String {
        switch self {
        case .project(let what): what.words
        case .bot(let what): what.words
        case .refused(_, let why), .failed(let why): flowing(why)
        case .referenced(let bot, let references): references.words(of: bot)
        case .unknown(let it):
            "Pixelbots didn't answer, so \(inALine(it.name)) may be deleted or not. "
                + "If it's still in the list in a few minutes, try again."
        }
    }
}

extension ProjectDeletion {
    fileprivate var words: String {
        "This can't be undone. \(counted), its chat and its memories go. So do Pixelbots’ older "
            + "backups of this factory, with all its projects; a new one is made without this project. "
            + "The folder on this Mac, its branches and the bots stay."
    }

    /// `12 cards (3 open), 2 files`
    private var counted: String {
        let of = { (count: Int, one: String) in "\(count) \(one)\(count == 1 ? "" : "s")" }
        let open = open == 0 ? "" : " (\(open) open)"
        return "\(of(cards, "card"))\(open), \(of(files, "file"))"
    }
}

extension BotDeletion {
    /// What goes, and under it what stays without the bot.
    fileprivate var words: String {
        let goes = ["This can't be undone.", ofMemories, ofFolder].compactMap(\.self)
        let stays = [ofCards, ofProjects, "What it said and did stays."].compactMap(\.self)
        return "\(goes.joined(separator: " "))\n\(stays.joined(separator: " "))"
    }

    /// Words of memories it let go lately may be all there is.
    private var ofMemories: String? {
        guard backups else { return nil }
        let (go, them) =
            switch memories {
            case 0: ("What's left of its memories goes", "it")
            case 1: ("Its memory goes", "it")
            default: ("Its \(memories) memories go", "them")
            }
        return "\(go), and Pixelbots’ older backups of this factory with \(them); "
            + "a new one is made without \(them)."
    }

    private var ofFolder: String {
        let its = "Its folder, \(inALine(folder)), goes"
        guard committed else { return "\(its)." }
        let lost = uncommitted ? " Changes in it that aren't committed are lost." : ""
        return "\(its); what was committed of it stays in Git.\(lost)"
    }

    private var ofCards: String? {
        switch cards {
        case 0: nil
        case 1: "Its open card stays, with no bot on it."
        default: "Its \(cards) open cards stay, with no bot on them."
        }
    }

    private var ofProjects: String? {
        let names = projects.map(inALine)
        guard let last = names.last else { return nil }
        guard names.count > 1 else { return "The project \(last) goes on without it." }
        return "The projects \(names.dropLast().joined(separator: ", ")) and \(last) go on without it."
    }
}

extension RpcError.References {
    /// The groups are generated here, never parsed from forged's prose.
    fileprivate func words(of bot: String) -> String {
        let groups = [
            ("Routine", "Routines", routines), ("Workflow", "Workflows", workflows),
            ("Policy", "Policies", policies),
        ]
        let lines = groups.compactMap { one, many, names -> String? in
            guard !names.isEmpty else { return nil }
            return "\(names.count == 1 ? one : many): \(names.map(inALine).joined(separator: ", "))"
        }
        return "Ask a bot to change these so they no longer name \(inALine(bot)):\n\n"
            + lines.joined(separator: "\n")
    }
}

extension RpcError {
    /// Why something can't be deleted, and what to do about it in the Mac
    /// app: forged's own words name a command. None for a reason this app
    /// doesn't know, which forged's words then say.
    public func whyItStays(_ it: Deletable) -> String? {
        guard case .known(let reason)? = inTheWay else { return nil }
        return switch it {
        case .project: whyAProjectStays(reason)
        case .bot(let bot):
            reason == .references ? references?.words(of: bot) : whyABotStays(reason)
        }
    }

    private func whyAProjectStays(_ reason: InTheWay) -> String? {
        switch reason {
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
        case .lead, .routine, .workflowFile, .policy, .references: nil
        }
    }

    private func whyABotStays(_ reason: InTheWay) -> String? {
        switch reason {
        case .lead: "It leads the factory. Make another bot the lead first."
        case .run: "It's still at work. Let it end first, or stop it."
        case .workflow: "A workflow that needs it still goes on. Let it end first."
        case .asks: "Something of its waits for your answer. Give it first, under \"Waiting for you\"."
        case .routine: name.map { "The routine \(inALine($0)) names it. \(Self.askABot)" }
        case .workflowFile: name.map { "The workflow \(inALine($0)) needs it. \(Self.askABot)" }
        case .policy: name.map { "The policy \(inALine($0)) names it. \(Self.askABot)" }
        case .main, .comesIn, .uncommitted, .references: nil
        }
    }

    private static let askABot = "Ask a bot to change that first."
}
