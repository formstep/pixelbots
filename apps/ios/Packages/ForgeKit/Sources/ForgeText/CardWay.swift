import ForgeWire

/// Which workflow a card goes through.
public enum CardWay {
    /// One that has begun keeps its way.
    public static func canChoose(_ card: CardInfo) -> Bool {
        card.version != nil && [.known(.backlog), .known(.ready)].contains(card.column)
            && card.run == nil && card.workflowRun == nil
    }

    /// Those a card can start.
    public static func ways(_ all: [WorkflowInfo]) -> [WorkflowInfo] { all.filter { $0.input == "card" } }
}

extension SnapshotInfo {
    /// What the command would have thrown away.
    public var held: String {
        switch kind {
        case .known(.resetHard), .known(.discardChanges): "Changes that weren't committed"
        case .known(.clean): "Files git didn't know"
        case .known(.forcePush): "Commits on the remote"
        case .known(.deleteBranch): "A branch"
        case .known(.dropStash): "Changes that were set aside"
        case .known(.dropReflog): "Commits no branch had"
        case .known(.deleteRef): "A tag or branch"
        case .known(.restore): "How it was before you brought something back"
        case .other: "Files"
        }
    }
}
