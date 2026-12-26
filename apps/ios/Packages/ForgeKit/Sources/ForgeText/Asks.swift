import ForgeWire

extension Ask {
    /// What stands after "asks you" on a bot's row: `to run a command`
    /// (docs/spec-ios.md §5.9). None for what the app can't name.
    public func inAFewWords(card: Int?) -> String? {
        switch self {
        case .question(let about):
            inALine(about) + (card.map { " for #\($0)" } ?? "")
        case .permission(.command): "to run a command"
        case .permission(.file(.known(let op))): "to \(op.rawValue) a file"
        case .permission(.card): "to change a card"
        case .permission(.tool): "to call a tool"
        case .budget: "to go on"
        case .runStart(let bot): "to start \(inALine(bot))"
        case .gate: "at a gate"
        // It's a sentence of its own (`words`), and no bot's row says it.
        case .done: nil
        case .permission(.file(.other)), .permission(.other), .other: nil
        }
    }
}

extension Ask.Done {
    /// As on the Mac (crates/forge/src/asks/done.rs).
    public var words: String {
        if didntComeIn { return "#\(card) didn't come in, twice in a row: try again?" }
        let ended = workflow.map { "has gone through \(inALine($0))" } ?? "is finished"
        return "#\(card) \(ended): done?"
    }

    /// Whether its work didn't come in, twice in a row.
    public var didntComeIn: Bool { missed?.again == true }
}

extension ApprovalInfo {
    /// What its notice says where it arose, as far as a list tells:
    /// `developer asks to run a command`, `#61 is finished: done?`.
    public var notice: String {
        if case .done(let done) = ask { return done.words }
        let who = requestedBy == "forge" ? "Forge" : inALine(requestedBy)
        return "\(who) asks \(ask.inAFewWords(card: nil) ?? "you something")"
    }
}

/// How many wait in another factory: `4 wait for you`.
public func waitForYou(_ count: Int) -> String {
    count == 1 ? "1 waits for you" : "\(count) wait for you"
}
