/// One board of `board.list`.
public struct BoardSummary: Decodable, Hashable, Sendable {
    public var project: String
    /// The numbers of its cards.
    public var numbers: [Int]
}

public struct BoardInfo: Decodable, Hashable, Sendable {
    public var columns: [BoardColumn]
    public var cards: [CardInfo]
}

public struct BoardColumn: Decodable, Hashable, Sendable {
    public var column: ColumnInfo
}

/// A column: on the wire one of the five words, or `{ id, name, as }` for
/// one the board names itself.
public struct ColumnInfo: Hashable, Sendable {
    public var id: String
    public var name: String
    public var actsAs: Word<CardColumn>

    public init(_ word: Word<CardColumn>) {
        id = word.text
        actsAs = word
        name =
            switch word {
            case .known(.backlog): "Backlog"
            case .known(.ready): "Ready"
            case .known(.inProgress): "In progress"
            case .known(.review): "Review"
            case .known(.done): "Done"
            case .other(let text): text
            }
    }
}

extension ColumnInfo: Decodable {
    private enum Keys: String, CodingKey {
        case id, name
        case actsAs = "as"
    }

    public init(from decoder: any Decoder) throws {
        if let word = try? decoder.singleValueContainer().decode(String.self) {
            self.init(Word(word))
            return
        }
        let container = try decoder.container(keyedBy: Keys.self)
        self.init(try container.decode(Word<CardColumn>.self, forKey: .actsAs))
        id = try container.decode(String.self, forKey: .id)
        name = try container.decode(String.self, forKey: .name)
    }
}

public struct CardInfo: Decodable, Hashable, Sendable {
    public var number: Int
    /// What the column it's in acts as.
    public var column: Word<CardColumn>
    /// The column it's shown in; none is the one of the five `column` is.
    public var place: BoardColumn?
    public var title: String
    /// What it asks for.
    public var description: String?
    /// The project whose board it's on.
    public var project: String?
    public var priority: Word<CardPriority>
    public var assignee: Actor?
    public var createdAtMs: Int?
    public var updatedAtMs: Int
    /// None when its column says it all.
    public var standing: Word<Stands>?
    /// Set while its work comes in.
    public var coming: Coming?
    /// The newest run it started.
    public var run: CardRun?
    /// The run of its workflow, if it goes through one.
    public var workflowRun: CardWorkflowRun?
    /// The cards it waits for that aren't done.
    public var waitsFor: [Int]?
    /// The workflow you named for it; none is the factory's own way.
    public var workflow: String?
    /// Goes up with each change.
    public var version: Int?

    public var shownIn: ColumnInfo {
        place?.column ?? ColumnInfo(column)
    }
}

public struct CardWorkflowRun: Decodable, Hashable, Sendable {
    public enum Status: String, Sendable, CaseIterable {
        case running, paused, completed, failed, cancelled
        /// Only your answer moves it.
        case waitingGate = "waiting_gate"
    }

    public var number: Int
    public var status: Word<Status>
    /// Paused because you paused it, not because a step asks you.
    public var youPaused: Bool?

    public init(number: Int, status: Word<Status>, youPaused: Bool? = nil) {
        (self.number, self.status, self.youPaused) = (number, status, youPaused)
    }
}

/// Of a card's work that comes in, what a row says beside its standing.
public struct Coming: Hashable, Sendable {
    /// The card that comes in there before it, while it waits for that.
    public var after: Int?

    public init(after: Int? = nil) {
        self.after = after
    }
}

extension Coming: Decodable {
    private enum Keys: String, CodingKey {
        case now, after
    }

    /// `now` is `{ "after": 81 }`, or something else that's under way: the
    /// row says no more of that one, and nothing in it is an error.
    public init(from decoder: any Decoder) throws {
        let now = try? decoder.container(keyedBy: Keys.self)
            .nestedContainer(keyedBy: Keys.self, forKey: .now)
        after = try? now?.decodeIfPresent(Int.self, forKey: .after)
    }
}

/// What `card.show` says of a card.
public struct CardDetail: Decodable, Hashable, Sendable {
    public var card: CardInfo
    /// Who wrote what it asks for: the bot, if any of it may be a bot's.
    public var descriptionBy: Actor
    /// Whether a run that had read content from outside wrote its title or
    /// what it asks for. A Mac from before protocol 35 doesn't say.
    public var tainted: Bool?
}

public struct CardRun: Decodable, Hashable, Sendable {
    public var number: Int
    public var bot: String
    public var status: Word<RunStatus>
}

/// Who a card is for: `"you"`, `"forge"` or `{ "bot": "qa" }` on the wire.
public enum Actor: Hashable, Sendable {
    case you
    case forge
    case bot(String)
    /// Somebody this app doesn't know, by the word it was sent.
    case other(String)
}

extension Actor: Decodable {
    public init(from decoder: any Decoder) throws {
        let container = try decoder.singleValueContainer()
        if let word = try? container.decode(String.self) {
            self =
                switch word {
                case "you": .you
                case "forge": .forge
                default: .other(word)
                }
            return
        }
        let named = try container.decode([String: Anything].self)
        if case .text(let bot) = named["bot"] {
            self = .bot(bot)
        } else {
            self = .other(named.keys.sorted().first ?? "")
        }
    }
}

/// A value that's only looked at for whether it's text.
private enum Anything: Decodable {
    case text(String)
    case more

    init(from decoder: any Decoder) throws {
        let text = try? decoder.singleValueContainer().decode(String.self)
        self = text.map(Anything.text) ?? .more
    }
}
