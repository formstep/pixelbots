import ForgeWire
import Foundation

// What's written in the made-up factory, as it is on the wire. It starts as
// the files have it, and grows as you write and its bots answer.

struct DemoMessage: Codable, Sendable {
    var seq: Int
    var id: String
    var channel: String
    var author: String
    var authorKind: String
    var text: String
    var tsMs: Int
    var runId: String?
    var reply: Int?
    var approval: Approval?

    struct Approval: Codable, Sendable {
        struct Asks: Codable, Sendable {
            var id: Int
            var what: String
        }
        var asks: Asks?
    }
}

struct DemoRun: Codable, Sendable {
    var number: Int
    var id: String
    var bot: String
    var channel: String
    var status: String
    var standing: String
    var createdAtMs: Int
    var updatedAtMs: Int
    var error: String?
    var card: Int?
    var cardTitle: String?
    var routine: String?
    var asked: String?
    var said: String?

    var isActive: Bool { ["queued", "running", "waiting"].contains(status) }
}

struct DemoStep: Codable, Sendable {
    var kind = "tool_call"
    var tool: String
    var summary: String
    var status = "finished"
    var finishedAtMs: Int
}

struct DemoDetail: Encodable {
    var run: DemoRun
    var steps: [DemoStep]
}

struct DemoPreview: Encodable {
    struct Run: Encodable {
        var bot: String
        var card: Int?
    }
    var mentioned: Bool
    var channel: String
    var runs: [Run]
    var note: String?
    var unknownMentions: [String]
}

struct DemoPosted: Encodable {
    var message: DemoMessage
    var runs: [DemoRun]
    var note: String?
}

/// What a bot does and writes once it's asked.
struct DemoScript: Sendable {
    var steps: [(tool: String, on: String)]
    var says: String

    /// The lead's has what a chat has to show: a fold, code, bold and a list.
    static func of(_ bot: String, isLead: Bool) -> DemoScript {
        isLead
            ? DemoScript(
                steps: [
                    ("read_file", "src/export.rs"), ("read_file", "src/orders/query.rs"),
                    ("run_command", "cargo test export"), ("comment_on_card", "#83"),
                ],
                says: """
                    The export writes commas now. **One line** changes that, in `src/export.rs`:

                    ```rust
                    // Excel here opens a file with semicolons.
                    let mut rows = WriterBuilder::new()
                        .delimiter(b';')
                        .from_writer(out);
                    ```

                    I put it on #83, where backend-developer reads it when its run ends:

                    - The header row has them too.
                    - A name with a semicolon in it is quoted.
                    """)
            : DemoScript(
                steps: [("read_file", "README.md")],
                says: "I looked. **Nothing is broken** here, so I changed nothing.")
    }

    /// Its words in pieces, as a model writes them.
    var pieces: [String] {
        var pieces: [String] = []
        for character in says {
            if let last = pieces.last, !(last.last?.isWhitespace ?? true) {
                pieces[pieces.count - 1].append(character)
            } else {
                pieces.append(String(character))
            }
        }
        return pieces
    }
}

/// One factory's chats and runs.
struct DemoChats: Sendable {
    /// The factory's, as the command that sets it.
    private var model = ":model claude opus"
    private var individual: [String: String] = [:]

    private var selected: String? {
        guard model != ":model default" else { return nil }
        return model.split(separator: " ").last.map(String.init)
    }

    /// Like the Mac, keep a pixelbot's choice across factory changes and
    /// publish its effective model. The read-only Settings preview stays raw.
    mutating func modelStatus(_ text: String) -> String? {
        guard text == ":model" || text.hasPrefix(":model ") else { return nil }
        let fields = text.split(separator: " ")
        if fields.count > 1, fields[1].hasPrefix("@") {
            let bot = String(fields[1].dropFirst())
            guard bots.contains(bot) else { return nil }
            if fields.count == 3, fields[2] == "default" { individual[bot] = nil }
            if fields.count == 4 { individual[bot] = String(fields[3]) }
            let current = selected ?? "Claude default"
            let saved = fields.count > 2 ? " · saved" : ""
            let prefix = ":model @\(bot) · "
            guard let choice = individual[bot] else { return prefix + "\(current) · inherits factory" + saved }
            if model != ":model default", current.hasPrefix("gpt-") == choice.hasPrefix("gpt-") {
                return prefix + "\(choice) · individual model" + saved
            }
            return prefix + "\(current) · \(choice) inactive with this factory setting" + saved
        }
        if fields.count > 1 { model = text }
        let label = selected ?? "factory defaults (Claude default)"
        return ":model · \(label)" + (fields.count > 1 ? " · saved" : "")
    }

    var messages: [String: [DemoMessage]] = [:]
    var runs: [DemoRun] = []
    var steps: [Int: [DemoStep]] = [:]
    /// Those you stopped, which write no more.
    var stopped: Set<Int> = []
    /// Those whose reply went on when the phone came.
    var begun: Set<Int> = []
    let bots: [String]
    let lead: String?
    private(set) var seq: Int

    init(file: Data?, bots: [String], lead: String?, seq: Int) {
        struct File: Decodable {
            var messages: [String: [DemoMessage]]?
            var runs: [DemoRun]?
            var steps: [String: [DemoStep]]?

            enum CodingKeys: String, CodingKey {
                case messages = "channel.history"
                case runs = "run.list"
                case steps = "run.get"
            }
        }
        let file = file.flatMap { try? Wire.decode(File.self, from: $0) }
        messages = file?.messages ?? [:]
        runs = file?.runs ?? []
        steps = Dictionary(
            uniqueKeysWithValues: (file?.steps ?? [:]).compactMap { number, steps in
                Int(number).map { ($0, steps) }
            })
        (self.bots, self.lead, self.seq) = (bots, lead, seq)
        if bots.contains("tester") { messages["@tester"] = Self.old("tester") }
    }

    /// A bot's chat from before the lead had one for everyone, longer than
    /// one page of it.
    private static func old(_ bot: String) -> [DemoMessage] {
        let rows = (1...60).map { "    assert_eq!(total(\($0)), \($0 * 19));" }
        let last = """
            All of them pass. What each one checks:

            | Test | What it checks | Orders | How long it takes |
            |---|---|---:|---:|
            | `total_of_one` | One order, with its tax | 1 | 4 ms |
            | `total_of_many` | The sum of a whole month | 12,000 | 380 ms |

            ```rust
            #[test]
            fn totals() {
            \(rows.joined(separator: "\n"))
            }
            ```

            The whole log is on [example.com](https://example.com/log).
            """
        let long = (1...400).map { "Order \($0) has its tax and its total, to the cent." }
        return (1...130).map { number in
            let isYours = !number.isMultiple(of: 2)
            let says =
                switch number {
                case 130: last
                case 120: long.joined(separator: " ")
                default:
                    isYours ? "Run test \(number) again." : "Test \(number - 1) passes, twice in a row."
                }
            return DemoMessage(
                seq: number, id: "old-\(number)", channel: "@\(bot)", author: isYours ? "you" : bot,
                authorKind: isYours ? "you" : "bot", text: says,
                // From the 1st of December, some each day.
                tsMs: 1_796_112_000_000 + number * 5_400_000)
        }
    }

    func history(_ channel: String, before: Int?, limit: Int) -> [DemoMessage] {
        (messages[channel] ?? []).filter { $0.seq < before ?? .max }.suffix(limit)
    }

    mutating func write(
        _ text: String, by author: String, kind: String, in channel: String, at ms: Int,
        run: DemoRun? = nil, reply: Int? = nil
    ) -> DemoMessage {
        seq += 1
        let message = DemoMessage(
            seq: seq, id: "demo-\(seq)", channel: channel, author: author, authorKind: kind,
            text: text, tsMs: ms, runId: run?.id, reply: reply)
        messages[channel, default: []].append(message)
        return message
    }

    /// The number of an event that's no message.
    mutating func happened() -> Int {
        seq += 1
        return seq
    }

    mutating func start(_ bot: String, in channel: String, card: CardInfo?, at ms: Int) -> DemoRun {
        let number = (runs.map(\.number).max() ?? 0) + 1
        let run = DemoRun(
            number: number, id: "demo-run-\(number)", bot: bot, channel: channel, status: "running",
            standing: "working", createdAtMs: ms, updatedAtMs: ms, card: card?.number,
            cardTitle: card?.title)
        runs.insert(run, at: 0)
        return run
    }

    mutating func end(_ run: Int, as status: String, standing: String, at ms: Int) {
        guard let at = runs.firstIndex(where: { $0.number == run }) else { return }
        (runs[at].status, runs[at].standing, runs[at].updatedAtMs) = (status, standing, ms)
    }

    /// What `text` would start, as forged plans it.
    func plan(_ text: String, in channel: String, cards: [CardInfo]) -> DemoPreview {
        // `:model` alone asks which one it is.
        if text.hasPrefix(":model") {
            return DemoPreview(
                mentioned: false, channel: channel, runs: [], note: text == ":model" ? model : text,
                unknownMentions: [])
        }
        let names = text.matches(of: /(?:^|[\s(])@([a-z0-9-]+)/).map { String($0.1) }
        let known = names.filter(bots.contains)
        let unknown = names.filter { !bots.contains($0) }
        let card = cards.first { channel == "#\($0.number)" }
        var note: String?
        var runs = known.map { DemoPreview.Run(bot: $0) }
        if known.isEmpty, let card {
            if let run = self.runs.first(where: { $0.card == card.number && $0.isActive }) {
                note = "\(run.bot) reads it when its run ends"
            } else if case .bot(let bot) = card.assignee, (card.waitsFor ?? []).isEmpty {
                runs = [DemoPreview.Run(bot: bot, card: card.number)]
            }
        } else if known.isEmpty, unknown.isEmpty, let lead {
            runs = [DemoPreview.Run(bot: lead)]
        }
        return DemoPreview(
            mentioned: !names.isEmpty, channel: channel, runs: runs, note: note,
            unknownMentions: unknown)
    }
}
