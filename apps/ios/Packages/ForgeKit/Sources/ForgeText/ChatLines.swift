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
        let answers = Set(messages.lazy.filter { $0.authorKind == .known(.forge) }
            .compactMap { $0.approval?.answers?.id })
        var shown: [Word] = []
        shown.reserveCapacity(messages.count + writing.count)
        var positions: [Spot] = []
        positions.reserveCapacity(messages.count + writing.count)
        for message in messages {
            // Your shell's output is yours, on the Mac.
            guard message.authorKind != .known(.shell), !message.omitsNotice else { continue }
            // An answer stands in place of its resolved ask, with your
            // words. A gone ask has no resolution and keeps its whole line.
            if message.authorKind == .known(.forge), let ended = message.ended, ended.how != .unknown,
               let id = message.approval?.asks?.id, answers.contains(id) {
                continue
            }
            shown.append(.message(message.resolvedNotice()))
            let spot = spots.isEmpty ? nil : spots[message.replyId]
            positions.append(spot ?? Spot(after: message.seq, place: 0))
        }
        for reply in writing {
            shown.append(.writing(reply.id, run: reply.run))
            positions.append(spots[reply.id] ?? Spot(after: .max, place: 0))
        }
        // Usually even the live reply is already in place. When a reply
        // stayed behind, sort only indices, preserving ties in source order.
        if zip(positions, positions.dropFirst()).contains(where: { $0 > $1 }) {
            let order = shown.indices.sorted { positions[$0] < positions[$1] }
            words = order.map { shown[$0] }
        } else {
            words = shown
        }
    }

    /// Place results among the already ordered words, without changing where
    /// streamed replies stand or assigning fabricated server sequence numbers.
    public func showing(_ results: ChatResults) -> ChatWords {
        if results.inserted.isEmpty && results.removed.isEmpty { return self }
        // Results arrive in time order. Messages can go back in time
        // after a streamed reply, so keep their order and advance only
        // the results that precede the next retained message.
        var pending = results.inserted[...]
        var changed: [Word] = []
        changed.reserveCapacity(words.count + pending.count)
        for word in words {
            if case .message(let message) = word {
                if results.removed.contains(message.id) { continue }
                while let next = pending.first, next.tsMs < message.tsMs {
                    changed.append(.message(pending.removeFirst()))
                }
            }
            changed.append(word)
        }
        for result in pending { changed.append(.message(result)) }
        return ChatWords(words: changed)
    }

    private init(words: [Word]) { self.words = words }
}

/// The lines of a chat. `waiting` are the asks you haven't answered, and
/// `foldsRuns` whether what a run wrote on its way is folded once it ended.
public func chatLines(
    _ chat: ChatWords, runs: [RunSummary], waiting: Set<Int>, foldsRuns: Bool, at moment: Moment
) -> [ChatLine] {
    let known = Dictionary(runs.map { ($0.id, $0) }) { first, _ in first }
    var last: [String: MessageInfo.ID] = [:]
    var told: Set<String> = []
    for case .message(let message) in chat.words {
        guard let run = message.runId, known[run] != nil else { continue }
        if message.authorKind == .known(.bot) { last[run] = message.id }
        // forged says itself why a run failed.
        if message.authorKind == .known(.forge), message.approval == nil { told.insert(run) }
    }
    var lines: [ChatLine] = []
    lines.reserveCapacity(chat.words.count + 1)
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
        if let run, lines.last?.isOfItsRun == true { ends[run.id] = lines.count }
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
