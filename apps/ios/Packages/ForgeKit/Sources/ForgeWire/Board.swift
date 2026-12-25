/// One board of `board.list`.
public struct BoardSummary: Decodable, Hashable, Sendable {
    public var project: String
    /// The numbers of its cards.
    public var numbers: [Int]
}

public struct BoardInfo: Decodable, Hashable, Sendable {
    /// The project whose board it is, or `BoardParams.all`.
    public var project: String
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
    public var project: String
    /// What the column it's in acts as.
    public var column: Word<CardColumn>
    /// The column it's shown in; none is the one of the five `column` is.
    public var place: BoardColumn?
    public var title: String
    public var priority: Word<CardPriority>
    public var assignee: Actor?
    public var updatedAtMs: Int
    /// The newest run it started.
    public var run: CardRun?
    /// The cards it waits for that aren't done.
    public var waitsFor: [Int]?

    public var shownIn: ColumnInfo {
        place?.column ?? ColumnInfo(column)
    }
}

public struct CardRun: Decodable, Hashable, Sendable {
    public var number: Int
    public var bot: String
    public var status: Word<RunStatus>
    public var waitReason: Word<WaitReason>?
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
