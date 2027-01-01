import ForgeWire

/// One thing in a chat, from the top down (docs/spec-ios.md §5.3).
public enum ChatLine: Identifiable, Hashable, Sendable {
    /// "Today", "Yesterday", "12 June".
    case day(String)
    case yours(MessageInfo)
    /// A bot's message. A run on a card that ended is its last message, with
    /// what it wrote before that folded.
    case bots(MessageInfo, earlier: [MessageInfo])
    /// A reply being written, by its id.
    case writing(String)
    /// How a run goes that hasn't ended: under its newest words, or at the
    /// end with its bot's name while it has none.
    case live(RunSummary, isNamed: Bool)
    /// A muted line of Forge's.
    case forges(MessageInfo)
    /// The notice of something that still waits for you.
    case asks(MessageInfo.ID, id: Int, what: String)
    /// A run that ended otherwise than by finishing.
    case ended(RunSummary)

    public var id: String {
        switch self {
        case .day(let day): "day \(day)"
        case .yours(let message), .forges(let message): message.id
        case .bots(let message, _): message.replyId
        case .writing(let id): id
        case .live(let run, _): "live \(run.id)"
        case .asks(let message, _, _): message
        case .ended(let run): "end \(run.id)"
        }
    }
}

extension MessageInfo: Identifiable {
    /// What its reply was called while it was written, so that it takes that
    /// one's place and nothing moves.
    public var replyId: String {
        guard let runId, let reply else { return id }
        return "\(runId)/\(reply)"
    }
}

/// Where a reply stands that was seen as it was written: after the message
/// that was the newest when it began, by its number. It stays there once it's
/// a message, though others may have come in between, so that nothing moves.
public struct Spot: Hashable, Comparable, Sendable {
    let after: Int
    /// Among those after the same message.
    let place: Int

    public init(after: Int, place: Int) {
        (self.after, self.place) = (after, place)
    }

    /// Whether it isn't known yet which message was the newest.
    public var isOpen: Bool { after == .max }

    public func closed(after seq: Int) -> Spot { Spot(after: seq, place: place) }

    public static func < (one: Spot, other: Spot) -> Bool {
        (one.after, one.place) < (other.after, other.place)
    }
}

/// A chat's messages and the replies being written, whose ids and runs
/// `writing` has. `spots` are by a reply's id.
public struct ChatWords: Sendable {
    fileprivate enum Word {
        case message(MessageInfo)
        case writing(String, run: String)
    }

    fileprivate let words: [Word]

    public init(
        _ messages: [MessageInfo], writing: [(id: String, run: String)] = [],
        spots: [String: Spot] = [:]
    ) {
        // Your shell's output is yours, on the Mac.
        let answers = Set(messages.filter { $0.authorKind == .known(.forge) }.compactMap { $0.approval?.answers?.id })
        let shown = messages.filter { message in
            guard message.authorKind != .known(.shell), !message.omitsNotice else { return false }
            // An answer stands in place of its resolved ask, with your
            // words. A gone ask has no resolution and keeps its whole line.
            if message.authorKind == .known(.forge), let ended = message.ended, ended.how != .unknown,
               let id = message.approval?.asks?.id, answers.contains(id) {
                return false
            }
            return true
        }.map { $0.resolvedNotice() }
        if spots.isEmpty, writing.isEmpty, !zip(shown, shown.dropFirst()).contains(where: { $0.seq > $1.seq }) {
            words = shown.map(Word.message)
            return
        }
        let all =
            shown.map { (Word.message($0), spots[$0.replyId] ?? Spot(after: $0.seq, place: 0)) }
            + writing.map {
                (.writing($0.id, run: $0.run), spots[$0.id] ?? Spot(after: .max, place: 0))
            }
        words = all.enumerated()
            .sorted { ($0.element.1, $0.offset) < ($1.element.1, $1.offset) }
            .map(\.element.0)
    }

    /// Place results among the already ordered words, without changing where
    /// streamed replies stand or assigning fabricated server sequence numbers.
    public func showing(_ results: ChatResults) -> ChatWords {
        if results.inserted.isEmpty && results.removed.isEmpty { return self }
        var changed = words.filter { word in
            if case .message(let message) = word { return !results.removed.contains(message.id) }
            return true
        }
        for message in results.inserted {
            let at = changed.firstIndex { word in
                if case .message(let next) = word { return next.tsMs > message.tsMs }
                return false
            } ?? changed.endIndex
            changed.insert(.message(message), at: at)
        }
        return ChatWords(words: changed)
    }

    private init(words: [Word]) { self.words = words }

    fileprivate var messages: [MessageInfo] {
        words.compactMap { if case .message(let message) = $0 { message } else { nil } }
    }
}

/// The lines of a chat. `waiting` are the asks you haven't answered, and
/// `foldsRuns` whether what a run wrote on its way is folded once it ended.
public func chatLines(
    _ chat: ChatWords, runs: [RunSummary], waiting: Set<Int>, foldsRuns: Bool, at moment: Moment
) -> [ChatLine] {
    let known = Dictionary(runs.map { ($0.id, $0) }) { first, _ in first }
    var last: [String: MessageInfo.ID] = [:]
    var told: Set<String> = []
    for message in chat.messages {
        guard let run = message.runId else { continue }
        if message.authorKind == .known(.bot) { last[run] = message.id }
        // forged says itself why a run failed.
        if message.authorKind == .known(.forge), message.approval == nil { told.insert(run) }
    }
    var lines: [ChatLine] = []
    // Where each run's newest words end.
    var ends: [String: Int] = [:]
    var earlier: [String: [MessageInfo]] = [:]
    var day: String?
    var newest = Int.min
    var tomorrow = Int.min
    for word in chat.words {
        guard case .message(let message) = word else {
            if case .writing(let id, let run) = word {
                lines.append(.writing(id))
                ends[run] = lines.count
            }
            continue
        }
        let run = message.runId.flatMap { known[$0] }
        let isLast = message.runId.map { last[$0] == message.id } ?? true
        if foldsRuns, !isLast, message.authorKind == .known(.bot), run?.hasEnded == true {
            earlier[message.runId ?? "", default: []].append(message)
            continue
        }
        // Under a reply that kept its place there may be something older.
        newest = max(newest, message.tsMs)
        if newest >= tomorrow {
            let its = moment.heading(newest)
            if its != day { lines.append(.day(its)) }
            day = its
            tomorrow = moment.nextDay(after: newest)
        }
        lines.append(line(message, earlier: earlier[message.runId ?? ""] ?? [], waiting))
        if let run = message.runId, lines.last?.isOfItsRun == true { ends[run] = lines.count }
        if let run, isLast, message.authorKind == .known(.bot), run.endedShort,
            !(run.status == .known(.failed) && told.contains(run.id))
        {
            lines.append(.ended(run))
        }
    }
    let going = runs.filter(\.isActive).sorted { $0.createdAtMs < $1.createdAtMs }
    let said = going.compactMap { run in ends[run.id].map { (run, $0) } }
    for (run, end) in said.sorted(by: { $0.1 > $1.1 }) {
        lines.insert(.live(run, isNamed: false), at: end)
    }
    return lines + going.filter { ends[$0.id] == nil }.map { .live($0, isNamed: true) }
}

extension ChatLine {
    /// Whether it's what a run said or asks, and not a notice about it.
    fileprivate var isOfItsRun: Bool {
        switch self {
        case .bots, .asks: true
        default: false
        }
    }
}

private func line(
    _ message: MessageInfo, earlier: [MessageInfo], _ waiting: Set<Int>
) -> ChatLine {
    switch message.authorKind {
    case .known(.you): .yours(message)
    case .known(.bot): .bots(message, earlier: earlier)
    case .known(.forge), .known(.shell), .other:
        if message.ended == nil, let ask = message.approval?.asks, waiting.contains(ask.id) {
            .asks(message.id, id: ask.id, what: inALine(ask.what))
        } else {
            .forges(message)
        }
    }
}

extension RunSummary {
    /// Whether it ended otherwise than by finishing.
    public var endedShort: Bool {
        switch status {
        case .known(.failed), .known(.cancelled), .known(.interrupted), .known(.suspended),
            .known(.rejected):
            true
        case .known(.proposed), .known(.queued), .known(.running), .known(.waiting),
            .known(.completed), .other:
            false
        }
    }

    /// What stands after its state under its last message: `you stopped it
    /// at 10:46`, `cargo test exited 101`. `isHere` is whether forged is on
    /// this Mac, where a run that was cut off is let go on.
    public func ending(stoppedHere at: Int?, _ moment: Moment, isHere: Bool = false) -> String {
        if let at { return "you stopped it at \(moment.when(at))" }
        return switch status {
        case .known(.failed): error.map(flowing) ?? moment.when(updatedAtMs)
        case .known(.interrupted), .known(.suspended): isHere ? "it can go on" : "resume it on your Mac"
        default: moment.when(updatedAtMs)
        }
    }
}

extension Moment {
    /// Over the messages of a day.
    public func heading(_ atMs: Int) -> String {
        if isSameDay(atMs, ms) { return "Today" }
        return isYesterday(atMs) ? "Yesterday" : day(atMs)
    }
}
