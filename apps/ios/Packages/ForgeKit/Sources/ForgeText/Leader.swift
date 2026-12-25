import ForgeWire

/// Who leads the factory, as far as this phone knows. It's called by its
/// name and every other bot by its id, as on the Mac (docs/spec-ios.md §2).
public enum Leader: Hashable, Sendable {
    /// Not read yet.
    case unknown
    /// The factory has none, which the Mac allows until ADR 50 is built.
    case nobody
    case bot(BotInfo)

    /// The main project says which bot it is.
    public init(projects: [ProjectInfo]?, bots: [BotInfo]?) {
        guard let main = projects?.first(where: \.main), let bots else {
            self = .unknown
            return
        }
        guard let lead = main.answers else {
            self = .nobody
            return
        }
        self = bots.first { $0.id == lead }.map(Leader.bot) ?? .unknown
    }

    /// What Forge calls it: `Travis`, or `the lead` until its name is known.
    /// None where there's nobody to call.
    public var called: String? {
        switch self {
        case .bot(let lead): inALine(lead.name)
        case .unknown: "the lead"
        case .nobody: nil
        }
    }

    /// What a bot is called wherever it's named.
    public func shown(_ bot: String) -> String {
        if case .bot(let lead) = self, lead.id == bot { inALine(lead.name) } else { inALine(bot) }
    }

    // MARK: Its chat

    /// The place on the wire that's everyone's chat.
    public static let everyones = "all"

    /// Whether a place on the wire is the lead's chat. ADR 50 makes `#all`
    /// and the lead's own chat one place. Until the Mac does, both are it,
    /// and that's said only here (card #127 brings the one).
    public func isChat(_ place: String) -> Bool {
        if case .bot(let lead) = self, place == "@\(lead.id)" { return true }
        return place == Self.everyones
    }

    /// What a place is called: `Travis's chat`, `#csv-export`, `@qa`.
    public func chat(_ place: String) -> String {
        if isChat(place), let called { return "\(called)'s chat" }
        let isMarked = place.hasPrefix("@") || place.hasPrefix("#")
        return inALine(isMarked ? place : "#\(place)")
    }
}

extension ProjectInfo {
    /// `3 cards left`. None when none are.
    public var left: String? {
        open > 0 ? "\(open) \(open == 1 ? "card" : "cards") left" : nil
    }

    /// How its instructions begin.
    public var start: String? {
        ForgeText.start(of: about)
    }

    /// Its instructions whole, a paragraph each, with what hides marked.
    public var paragraphs: [String] {
        let lines = about.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline)
        let blocks = lines.split { $0.allSatisfy(\.isWhitespace) }
        return blocks.map { marked($0.joined(separator: "\n"), .many) }
    }

    /// The bots that work in it, the lead first, by what they're called.
    public func team(_ leader: Leader) -> [String] {
        let lead: [String] = if case .bot(let lead) = leader { [lead.id] } else { [] }
        return (lead + bots.filter { !lead.contains($0) }).map(leader.shown)
    }
}
