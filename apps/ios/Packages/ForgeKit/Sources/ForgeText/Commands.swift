import ForgeWire

/// What a message to Forge itself can be in the Mac app: `/` and a word. Only
/// what you type yourself is one.
public enum Command: String, CaseIterable, Hashable, Sendable {
    case newProject = "new-project"
    case newBot = "new-bot"
    case install
    case chat, waiting, board, files, memory, activity, results, knowledge, used, settings
    case pause, resume
    case putBack = "put-back"
    case about

    /// What goes after it.
    public enum Takes: Hashable, Sendable {
        case nothing
        /// Words of your own; what they're for.
        case words(String)
        case bot
        case project
    }

    public var takes: Takes {
        switch self {
        case .newProject: .words("what it's for")
        case .newBot: .words("what it should do")
        case .board, .files: .project
        case .memory: .bot
        case .chat, .waiting, .activity, .results, .knowledge, .used, .settings, .pause, .resume,
            .install, .putBack, .about:
            .nothing
        }
    }

    /// Whether it needs the forged on this Mac: a paired phone, or a Mac
    /// that's paired like one, may not ask for it.
    public var isForThisMac: Bool {
        switch self {
        case .files, .memory, .knowledge, .results, .pause, .resume, .install, .putBack, .about: true
        case .newProject, .newBot, .chat, .waiting, .board, .activity, .used, .settings:
            false
        }
    }

    /// What it does, for somebody who sees it for the first time.
    public func about(lead: String) -> String {
        switch self {
        case .newProject: "Say what you want built. \(lead) suggests a project, and you decide."
        case .newBot: "Say what a new bot should do. \(lead) suggests one, and you decide."
        case .install: "Add bots that somebody shares as a template"
        case .chat: "Talk with \(lead)"
        case .waiting: "What needs your answer"
        case .board: "A project's cards"
        case .files: "What a project's bots made"
        case .memory: "What a bot remembers"
        case .activity: "What happened, day by day"
        case .results: "Finished work, before and after"
        case .knowledge: "The glossary, documents and decisions"
        case .used: "How much of your plan is used"
        case .settings: "Models, limits and what runs by itself"
        case .pause: "Bots start nothing by themselves until you resume"
        case .resume: "Bots may start things by themselves again"
        case .putBack: "Bring back files a git command threw away"
        case .about: "Which Pixelbots this is, and whether all is well with it"
        }
    }
}

/// A command and the words after it, as you send it.
public struct Called: Hashable, Sendable {
    public var command: Command
    public var words: String

    public init(_ command: Command, _ words: String = "") {
        (self.command, self.words) = (command, words)
    }

    /// Why a text that begins with `/` is none.
    public enum Refusal: Error, Hashable, Sendable {
        case unknown(String)
        case needs(Command, String)

        public var said: String {
            switch self {
            case .unknown(let name): "There's no command /\(name). Type / to see them all."
            case .needs(let command, let what): "Say \(what) after /\(command.rawValue)."
            }
        }
    }

    /// None for a text that's a message. `/Users/me/x` is one: a command's
    /// name has no other slash.
    public static func read(_ text: String, bots: [String], projects: [String]) -> Result<Called, Refusal>? {
        guard text.first == "/" else { return nil }
        let name = text.dropFirst().prefix { !$0.isWhitespace }
        guard !name.contains("/") else { return nil }
        guard let command = Command(rawValue: name.lowercased()) else {
            return .failure(.unknown(String(name)))
        }
        let words = String(text.dropFirst(1 + name.count)).trimmingSpace
        switch command.takes {
        // Its sheet asks for the address, unless it's here.
        case .nothing: return .success(Called(command, command == .install ? words : ""))
        case .words(let what):
            return words.isEmpty ? .failure(.needs(command, what)) : .success(Called(command, words))
        case .bot:
            let bot = words.first == "@" ? String(words.dropFirst()) : words
            return bots.contains(bot) ? .success(Called(command, bot)) : .failure(.needs(command, "which bot"))
        case .project:
            let project = words.first == "#" ? String(words.dropFirst()) : words
            return projects.contains(project)
                ? .success(Called(command, project)) : .failure(.needs(command, "which project"))
        }
    }
}

extension String {
    fileprivate var trimmingSpace: String {
        String(drop(while: \.isWhitespace).reversed().drop(while: \.isWhitespace).reversed())
    }
}

extension Called {
    /// What asks for a project or a bot in the factory's chat, by how it
    /// begins (ADR 50); none for the other commands. It's the lead who
    /// proposes, or the first other bot that may.
    public func asks(bots: [BotInfo], lead: String?) -> Result<String, NoProposer>? {
        let begins: String
        let rule: String
        let may: [String]
        switch command {
        case .newProject:
            (begins, rule) = ("New project", "projects")
            may = bots.filter { $0.proposesProjects == true }.map(\.id)
        case .newBot:
            (begins, rule) = ("New bot", "bots")
            may = bots.filter { $0.proposesBots == true }.map(\.id)
        default: return nil
        }
        guard let proposer = may.first(where: { $0 == lead }) ?? may.first else {
            return .failure(NoProposer(rule: rule))
        }
        // A bot your words name would be asked in place of the lead.
        let names = words.split(whereSeparator: \.isWhitespace).contains { word in
            word.contains("@")
        }
        let to = proposer == lead && !names ? "" : "@\(proposer) "
        return .success("\(to)\(begins): \(words)")
    }

    public struct NoProposer: Error, Hashable, Sendable {
        /// The rule in its bot.toml that would let one.
        public var rule: String

        public init(rule: String) { self.rule = rule }

        public var said: String {
            "No bot here may propose one: `\(rule) = \"ask\"` in its bot.toml lets it."
        }
    }
}

/// One thing that what you're typing could become.
public enum Offer: Hashable, Sendable {
    case command(Command)
    /// A bot after `@`, or after a command that takes one.
    case bot(String)
    case project(String)
    case reference(Reference)
}

/// The list over the prompt while you type `/`, `@` or `#`.
public struct Offers: Hashable, Sendable {
    public var items: [Offer]
    public var isReference: Bool {
        if case .reference = items.first { true } else { false }
    }
    /// The text before the word that's being typed.
    private var before: String

    /// None where nothing fits. `isHere` is whether forged is on this Mac.
    public init?(
        for text: String, bots: [String], projects: [String], cards: [CardInfo] = [], isHere: Bool = true
    ) {
        let word = String(text.reversed().prefix { !$0.isWhitespace }.reversed())
        before = String(text.dropLast(word.count))
        if word.first != "@", let hash = text.lastIndex(of: "#"),
            hash == text.startIndex || text[text.index(before: hash)].isWhitespace
        {
            let query = text[text.index(after: hash)...].lowercased()
            before = String(text[..<hash])
            items = projects.filter { query.isEmpty || $0.lowercased().contains(query) }.map { .reference(.project($0)) }
            items += cards.sorted { $0.number > $1.number }.filter {
                query.isEmpty || String($0.number).contains(query) || $0.title.lowercased().contains(query)
            }.map { .reference(.card($0.number)) }
            if items.isEmpty { return nil }
            return
        }
        if text.first == "/" {
            guard let space = text.firstIndex(where: \.isWhitespace) else {
                items = Self.commands(word.dropFirst().lowercased())
                    .filter { isHere || !$0.isForThisMac }.map(Offer.command)
                if items.isEmpty { return nil }
                return
            }
            let command = Command(rawValue: text[text.index(after: text.startIndex)..<space].lowercased())
            guard let command else { return nil }
            // Only its first word is the bot; a project's name may have more.
            let isFirst = before.split(whereSeparator: \.isWhitespace).count == 1
            switch command.takes {
            case .bot where isFirst: items = Self.matching(word.trimmingMark("@"), bots).map(Offer.bot)
            case .project: items = Self.matching(text[space...].dropFirst().description, projects).map(Offer.project)
                before = String(text[...space])
            default:
                guard word.first == "@" else { return nil }
                items = Self.matching(word.trimmingMark("@"), bots).map(Offer.bot)
            }
        } else {
            guard word.first == "@", word.dropFirst().allSatisfy({ $0.isLetter || $0.isNumber || "-_".contains($0) })
            else { return nil }
            items = Self.matching(word.trimmingMark("@"), bots).map(Offer.bot)
        }
        if items.isEmpty { return nil }
    }

    /// The text once `offer` is taken.
    public func text(taking offer: Offer) -> String {
        switch offer {
        case .command(let command):
            return "/\(command.rawValue)" + (command.takes == .nothing ? "" : " ")
        case .bot(let bot): return "\(before)@\(bot) "
        case .project(let project): return "\(before)\(project)"
        case .reference(let reference): return "\(before)\(reference.written) "
        }
    }

    /// Those that begin with it first.
    private static func commands(_ start: String) -> [Command] {
        let all = Command.allCases
        let begin = all.filter { $0.rawValue.hasPrefix(start) }
        return begin + all.filter { !begin.contains($0) && $0.rawValue.hasWord(from: start) }
    }

    private static func matching(_ start: String, _ names: [String]) -> [String] {
        let start = start.lowercased()
        let begin = names.filter { $0.lowercased().hasPrefix(start) }
        // Written out, there's nothing left to choose.
        if begin.count == 1, begin[0].lowercased() == start { return [] }
        return begin + names.filter { !begin.contains($0) && $0.lowercased().hasWord(from: start) }
    }
}

extension String {
    /// Whether one of its words begins so: `ios-developer` from `dev`.
    fileprivate func hasWord(from start: String) -> Bool {
        split { "- _".contains($0) }.contains { $0.hasPrefix(start) }
    }

    fileprivate func trimmingMark(_ mark: Character) -> String {
        first == mark ? String(dropFirst()) : self
    }
}
