/// What a bot is told and what it may do, from `bot.about`.
public struct BotAbout: Decodable, Hashable, Sendable {
    /// Its instructions, as Markdown.
    public var told: String
    /// The model it has instead of the factory's.
    public var model: String?
    public var skills: [SkillAbout]
    /// By its own files, then what you allowed it on this Mac. What none of
    /// them covers, it asks about or can't do.
    public var rules: [RuleAbout]
    /// The factory's policies that hold for it, in words: they can only take
    /// away from the rules.
    public var policies: [String]
}

public struct SkillAbout: Decodable, Hashable, Sendable {
    public var id: String
    public var description: String
    /// What it says after its name and description; none if it can't be read.
    public var text: String?
}

/// One thing a bot may do, asks about or never does.
public struct RuleAbout: Decodable, Hashable, Sendable {
    public enum Mode: String, Sendable, CaseIterable {
        case always, ask, never
    }

    public var mode: Word<Mode>
    /// `read files`, or a command's rule as it's written.
    public var what: String
    public var isCommand: Bool
    /// You allowed it on this Mac; its files don't.
    public var byYou: Bool
}
