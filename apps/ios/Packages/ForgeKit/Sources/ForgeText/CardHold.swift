import ForgeWire

/// What the Mac app lets you hold back of a card, if anything.
public enum CardHold: Hashable, Sendable {
    /// Your yes, while its work is on its way in.
    case yes
    case pause(CardWorkflowRun)
    case goOn(CardWorkflowRun)

    public init?(_ card: CardInfo) {
        if card.standing == .known(.comingIn) {
            self = .yes
        } else if let flow = card.workflowRun {
            switch flow.status {
            case .known(.running): self = .pause(flow)
            case .known(.paused): self = .goOn(flow)
            default: return nil
            }
        } else {
            return nil
        }
    }

    /// What to ask first, if one click would cost something.
    public var question: String? {
        guard case .goOn(let flow) = self, flow.youPaused != true else { return nil }
        return "Its steps have used up their tries. Trying again gives them as many once more, and uses your plan."
    }

    public var words: String {
        switch self {
        case .yes: "Take back your yes"
        case .pause: "Pause"
        // Paused by itself, a step has used up its attempts: it gets them again.
        case .goOn(let flow): flow.youPaused == true ? "Go on" : "Try again"
        }
    }
}
