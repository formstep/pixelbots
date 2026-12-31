import ForgeWire

// What each ask takes for an answer in the Mac app, as
// crates/forge/src/asks.rs has it for `forge approval`. A phone's are
// `AskPage.Answers`, which are fewer.

/// The answers to an ask, each in a few words. What isn't there can't be
/// given.
public struct Answering: Hashable, Sendable {
    /// What a yes says.
    public var yes: String?
    /// What a no says that needs no words.
    public var no: String?
    /// A question's, the first being 1.
    public var choices: [String] = []
    public var keeps: Keeps?
    public var words: Words?
    public var edits: Edits?
    /// Said under them.
    public var under: [String] = []

    /// A yes that holds for more than this once.
    public struct Keeps: Hashable, Sendable {
        /// The rules it would keep, as they are.
        public var rules: [String]
        public var bot: String
        /// What it covers beyond what's shown, if it does.
        public var covers: String?
    }

    /// What your own words are.
    public enum Words: Hashable, Sendable {
        /// Why not: a no.
        case why(to: String)
        /// What's missing on a card, or what to do: a no.
        case missing(bot: String, again: Bool)
        /// The answer.
        case answer(to: String)

        public var isMissing: Bool {
            if case .missing = self { true } else { false }
        }

        public var hint: String {
            switch self {
            case .why(let bot): "Or tell \(bot) what to do instead"
            case .missing(_, let again): again ? "Not yet: say what to do" : "Not yet: say what's missing"
            case .answer: "Answer in your own words"
            }
        }
    }

    public enum Edits: Hashable, Sendable {
        /// The command as it's asked.
        case command(String)
        /// The text of a proposal, which is read first.
        case text
    }

    /// The most that words of your own are.
    public static let most = 4_000

    public init() {}

    public init(_ info: ApprovalInfo) {
        guard !info.holdsMore else {
            // No answer covers what isn't shown.
            under = [
                "This version of the app can't show all of it. Update the app, or answer it with "
                    + "forge approval show \(info.id) in a terminal."
            ]
            return
        }
        let who = AskPage.name(info.requestedBy)
        switch info.ask {
        case .permission(let permission): take(permission, who)
        case .budget(let budget): takes("Go on with \(inALine(budget.more))", "Stop the run")
        case .mention: takes("Seen", "Dismiss it")
        case .runStart: takes("Start it", "Start nothing")
        case .gate: takes("Pass it", "Stop it there")
        case .proposal: takes("Accept it", "Reject it")
        case .text(let text):
            takes(text.stale ? nil : "Accept it", "Reject it")
            edits = text.stale ? nil : .text
        case .mcpTools(let asked):
            if asked.isServerOnly {
                takes("Start it", "Leave it off")
            } else {
                takes("Offer them to bots", "Leave them out")
            }
        case .trust(let trust): take(trust)
        case .done(let done):
            yes = done.takesYes ? done.didntComeIn ? "Try again" : "Yes, it's done" : nil
            words = done.worksOn.map { .missing(bot: inALine($0), again: done.didntComeIn) }
            if yes == nil { under = ["It takes no yes until there's a place to bring it."] }
        case .question(let question):
            choices = question.choices.map(inALine)
            words = .answer(to: who)
        case .plan(let plan): takes(plan.stale == nil ? "Make it" : nil, "Make nothing")
        case .projectChange(let change):
            takes(change.stale == nil ? "Change it" : nil, "Leave it as it is")
        case .newBot(let asked): takes(asked.stale == nil ? "Make it" : nil, "Make nothing")
        case .botChange(let change):
            takes(change.stale == nil ? "Change it" : nil, "Leave it as it is")
        case .readCode(let asked):
            takes("Yes", "Not now")
            under = [
                "A yes covers the code of later projects too. Without one, "
                    + "\(inALine(asked.bot)) asks before it reads any."
            ]
        case .other: return
        }
        let more = info.ask.leftOut
        if more > 0, yes != nil {
            under.append("\(AskPage.leftOut(more)) Read the file before you answer.")
        }
    }

    private mutating func takes(_ yes: String?, _ no: String) { (self.yes, self.no) = (yes, no) }

    private mutating func take(_ trust: Ask.Trust) {
        // A yes to one that changed again is refused.
        let isStale = trust.stale == true
        switch trust.change {
        case .known(.new): takes(isStale ? nil : "Trust it", "Leave it out")
        case .known(.deleted): takes(isStale ? nil : "Accept the deletion", "Keep it")
        case .known(.changed): takes(isStale ? nil : "Trust the change", "Keep the old version")
        case .other: break
        }
    }

    private mutating func take(_ permission: Ask.Permission, _ who: String) {
        if case .other = permission.target { return }
        takes("Allow once", "Deny")
        words = .why(to: who)
        if case .command(let command) = permission.target { edits = .command(command.line) }
        switch permission.keep {
        case .rules(let rules) where !rules.isEmpty:
            keeps = Keeps(rules: rules, bot: who, covers: permission.target.covers(for: who))
        case .onlyOnce(let why): under = ["Only this once: \(inALine(why))."]
        case .rules, nil: break
        }
    }

    /// Whether there's any.
    public var isNone: Bool { yes == nil && no == nil && choices.isEmpty && words == nil }
}

extension Ask.Target {
    /// What a kept yes covers for one that starts work or puts a card in
    /// Done, which one rule allows: more than the card that's shown.
    fileprivate func covers(for bot: String) -> String? {
        let isYours =
            switch self {
            case .card(let card): card.ready != nil
            case .move(let move): move.isYours
            default: false
            }
        return isYours ? "It covers every card \(bot) starts or puts in Done later on your own message." : nil
    }
}

extension Ask.Move {
    /// Whether a bot makes it only for your own request
    /// (crates/forge-proto/src/approvals/cards.rs).
    fileprivate var isYours: Bool {
        let finishes = to.actsAs == .known(.done) && from.actsAs != .known(.done)
        return to.actsAs == .known(.ready) || finishes || !starts.isEmpty
    }
}
