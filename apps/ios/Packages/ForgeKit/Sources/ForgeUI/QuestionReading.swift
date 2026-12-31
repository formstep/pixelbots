import ForgeWire

/// Proof of seeing the end belongs to the exact ask, not its id. A change
/// invalidates it synchronously, even before SwiftUI starts the new task.
struct QuestionReading {
    private var shown: ApprovalInfo?
    private var end: ApprovalInfo?
    private var rested: ApprovalInfo?

    mutating func begin(_ ask: ApprovalInfo) {
        shown = ask
        end = nil
        rested = nil
    }

    mutating func sawEnd(of ask: ApprovalInfo) {
        if shown == ask { end = ask }
    }

    mutating func needsNewEnd(of ask: ApprovalInfo) {
        if shown == ask { end = nil }
    }

    mutating func rested(_ ask: ApprovalInfo) {
        if shown == ask { rested = ask }
    }

    func allows(_ ask: ApprovalInfo) -> Bool {
        shown == ask && end == ask && rested == ask
    }
}
