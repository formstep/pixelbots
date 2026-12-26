import ForgeWire

/// The line over the prompt: what sending does, or what came of it
/// (docs/spec-ios.md §5.4).
public struct Starts: Hashable, Sendable {
    public enum Part: Hashable, Sendable {
        case words(String)
        /// What a bot is called.
        case name(String)
    }

    /// The bot whose spark stands before it, if it's about one.
    public var bot: String?
    public var parts: [Part]
    /// Whether it says what went wrong.
    public var isBad = false

    public static let most = 100_000

    public init(bot: String? = nil, _ parts: Part..., isBad: Bool = false) {
        (self.bot, self.parts, self.isBad) = (bot, parts, isBad)
    }

    public var words: String {
        parts.map { part in
            switch part {
            case .words(let words), .name(let words): words
            }
        }.joined()
    }
}

/// Where a prompt's words go, as far as the line over it tells.
public enum Writing: Hashable, Sendable {
    /// In the lead's chat, where it goes without saying that the lead reads
    /// it.
    case leadsChat
    /// In a project, or on a page without a chat of its own.
    case elsewhere
    /// On a bot's page: the lead gets it, about that bot.
    case aboutBot(String)
    /// `bot` is the card's own, if it has one.
    case card(Card, bot: String?)

    /// What a card's bot has done, as far as writing to it goes.
    public enum Card: Hashable, Sendable {
        case open
        case finished
        /// Finished, and its work didn't come in, twice in a row.
        case missed

        /// How a no to Forge's question about it begins, if it asks one.
        fileprivate var no: String? {
            switch self {
            case .open: nil
            case .finished: "Not done: "
            case .missed: "Not yet: "
            }
        }
    }
}

extension Starts {
    /// What stands there while you write `text`. The Mac's answer is none
    /// until it comes.
    public static func writing(
        _ text: String, _ where: Writing, _ preview: PostPreview?, _ leader: Leader
    ) -> Starts? {
        guard !text.allSatisfy(\.isWhitespace) else { return nil }
        if text.unicodeScalars.count > most {
            return Starts(.words("A message is at most 100,000 characters."), isBad: true)
        }
        if text.hasPrefix("/") || text.hasPrefix("!") {
            return Starts(.words("Slash commands and ! work on your Mac. This goes as text."))
        }
        guard let preview else { return nil }
        if let unknown = preview.unknownMentions.first {
            return Starts(.words("No bot is called @\(inALine(unknown))."))
        }
        if let first = preview.runs.first {
            if case .card(let card, let own) = `where`, let no = card.no,
                !preview.mentioned || preview.runs.allSatisfy({ $0.bot == own })
            {
                return goesOn(no, first, leader)
            }
            return sending(preview.runs, first, `where`, leader)
        }
        if let note = preview.note { return Starts(.words(flowing(note))) }
        return Starts(.words("Sending starts no bot. Name one with @."))
    }

    private static func sending(
        _ runs: [PlannedRun], _ first: PlannedRun, _ where: Writing, _ leader: Leader
    ) -> Starts? {
        var starts = Starts(bot: first.bot, .words("Sending starts "))
        switch `where` {
        case .leadsChat:
            if case .bot(let lead) = leader, runs.allSatisfy({ $0.bot == lead.id }) { return nil }
        case .elsewhere, .aboutBot, .card: break
        }
        for (at, run) in runs.enumerated() {
            if at > 0 { starts.parts.append(.words(at == runs.count - 1 ? " and " : ", ")) }
            starts.parts.append(.name(leader.shown(run.bot)))
        }
        if let card = first.card { starts.parts.append(.words(", on #\(card)")) }
        if case .aboutBot(let bot) = `where` {
            starts.parts.append(.words(", about \(leader.shown(bot))"))
        }
        return starts
    }

    /// What you write answers Forge's question about the card with no. It does
    /// so only if it's for the card's bot: with another named, the card goes
    /// on asking.
    private static func goesOn(_ no: String, _ run: PlannedRun, _ leader: Leader) -> Starts {
        Starts(
            bot: run.bot, .words(no), .name(leader.shown(run.bot)),
            .words(" works on with what you write"))
    }

    /// What stands there once a message went from a screen that isn't its
    /// chat. `chat` is how that's called from there.
    public static func sent(_ bots: [String], to chat: String, _ leader: Leader) -> Starts {
        guard let first = bots.first else { return Starts(.words("It's in \(chat)")) }
        var starts = Starts(bot: first)
        for (at, bot) in bots.enumerated() {
            if at > 0 { starts.parts.append(.words(at == bots.count - 1 ? " and " : ", ")) }
            starts.parts.append(.name(leader.shown(bot)))
        }
        let rest = bots.count == 1 ? "is on it · its answer is" : "are on it · their answers are"
        starts.parts.append(.words(" \(rest) in \(chat)"))
        return starts
    }
}

/// The bots that can still be meant by the word you're writing, if it starts
/// with `@`: those whose id goes on as it does.
public func mentioned(in text: String, bots: [String]) -> [String] {
    guard let word = text.split(omittingEmptySubsequences: false, whereSeparator: \.isWhitespace)
        .last, word.first == "@"
    else { return [] }
    let start = word.dropFirst().lowercased()
    return bots.filter { $0.lowercased().hasPrefix(start) && $0 != start }
}

/// `text` with that word made into the bot's name, and room for the next.
public func mentioning(_ bot: String, in text: String) -> String {
    let end = text.lastIndex(of: "@") ?? text.endIndex
    return "\(text[..<end])@\(bot) "
}
