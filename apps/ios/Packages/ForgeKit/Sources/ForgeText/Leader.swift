import ForgeWire

/// Who leads the factory, as far as this phone knows. It's called by its id,
/// as every bot is (docs/spec-ios.md §2).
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

    /// What Forge calls it: `lead`, or `the lead` until it's known.
    /// None where there's nobody to call.
    public var called: String? {
        switch self {
        case .bot(let lead): inALine(lead.id)
        case .unknown: "the lead"
        case .nobody: nil
        }
    }

    // MARK: The factory's chat

    /// The place on the wire that's the factory's chat, where the lead
    /// answers what names nobody.
    public static let everyones = "all"

    /// Whether a place on the wire is the factory's chat. What's old may
    /// still name the lead by its id.
    public func isChat(_ place: String) -> Bool {
        if case .bot(let lead) = self, place == "@\(lead.id)" { return true }
        return place == Self.everyones
    }

    /// What a place is called: `the factory's chat`, `shop`, `#85`, `@qa`.
    public func chat(_ place: String) -> String {
        isChat(place) ? "the factory's chat" : inALine(place)
    }

    /// Where something is: `in the factory's chat`, `on #85`.
    public func at(_ place: String) -> String {
        "\(place.hasPrefix("#") ? "on" : "in") \(chat(place))"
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

    /// The bots that work in it, the lead first.
    public func team(_ leader: Leader) -> [String] {
        let lead: [String] = if case .bot(let lead) = leader { [lead.id] } else { [] }
        return (lead + bots.filter { !lead.contains($0) }).map(inALine)
    }
}
