import ForgeWire

extension Ask {
    /// What stands after "asks you" on a bot's row: `to run a command`
    /// (docs/spec-ios.md §5.9). None for what the app can't name.
    public func inAFewWords(card: Int?, _ leader: Leader) -> String? {
        switch self {
        case .question(let about):
            inALine(about) + (card.map { " for #\($0)" } ?? "")
        case .permission(.command): "to run a command"
        case .permission(.file(.known(let op))): "to \(op.rawValue) a file"
        case .permission(.card): "to change a card"
        case .permission(.tool): "to call a tool"
        case .budget: "to go on"
        case .runStart(let bot): "to start \(leader.shown(bot))"
        case .gate: "at a gate"
        case .permission(.file(.other)), .permission(.other), .other: nil
        }
    }
}

/// What the Waiting mark says aloud: `4 wait for you`.
public func waitForYou(_ count: Int) -> String {
    count == 1 ? "1 waits for you" : "\(count) wait for you"
}
