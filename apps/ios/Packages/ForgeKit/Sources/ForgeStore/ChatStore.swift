import ForgeText
import ForgeWire
import Foundation
import Observation

/// Whom or what a chat is with.
public enum Talk: Hashable, Sendable {
    /// The bot that leads.
    case lead
    case project(String)
    case card(Int)
    /// A bot's old chat on the Mac. Nothing is written there from here.
    case bot(String)

    /// The chat a place on the wire is.
    public init(place: String, _ leader: Leader) {
        if leader.isChat(place) {
            self = .lead
        } else if place.hasPrefix("#"), let number = Int(place.dropFirst()) {
            self = .card(number)
        } else if place.hasPrefix("@") {
            self = .bot(String(place.dropFirst()))
        } else {
            self = .project(place)
        }
    }

    /// The place on the wire it's read from.
    var source: String {
        switch self {
        case .lead: Leader.everyones
        case .project(let name): name
        case .card(let number): "#\(number)"
        case .bot(let id): "@\(id)"
        }
    }

    /// Where what's written in it goes.
    public var place: String? {
        if case .bot = self { nil } else { source }
    }
}

/// A bot's reply as it's written.
public struct Reply: Identifiable, Hashable, Sendable {
    public let run: Int
    public let runId: String
    public let number: Int
    public let bot: String
    public internal(set) var text: String

    /// The same as its message's, which takes its place.
    public var id: String { Self.id(runId, number) }

    public static func id(_ runId: String, _ number: Int) -> String {
        "\(runId)/\(number)"
    }
}

/// A message of yours that isn't the Mac's yet.
public struct Outgoing: Identifiable, Hashable, Sendable {
    public enum State: Hashable, Sendable {
        /// Written while the Mac wasn't reached.
        case held
        case going
        /// Sent, and no answer came: it may be there or not.
        case unconfirmed
        /// In forged's words.
        case refused(String)
    }

    public let id: UUID
    public let text: String
    public internal(set) var state: State
    /// What tells the Mac another try from another message.
    var request: UUID
    /// When it was first sent by that.
    var firstSent: Int?

    init(id: UUID, text: String, state: State) {
        (self.id, self.text, self.state, request) = (id, text, state, id)
    }

    /// Retention alone is not a sending attempt. This is the same recorded
    /// attempt time used by delivery, including after outbox restoration.
    public var hasBeenAttempted: Bool { firstSent != nil }

    /// The Mac keeps for 7 days what came of a message, by its id
    /// (docs/spec-relay.md §5.5). After that it would be another one to it.
    private static let longest = 6 * 24 * 60 * 60 * 1_000
    /// For how long one that wasn't confirmed goes again by itself.
    private static let recent = 10 * 60 * 1_000

    /// Whether it was first tried so long ago that it can't be sent again.
    /// `now` is as the wire has times.
    func isTooOld(at now: Int) -> Bool { !wasSent(within: Self.longest, of: now) }

    func isRecent(at now: Int) -> Bool { firstSent != nil && wasSent(within: Self.recent, of: now) }

    /// Either way: the phone's clock may have been set back since.
    private func wasSent(within span: Int, of now: Int) -> Bool {
        firstSent.map { abs(now - $0) < span } ?? true
    }
}

/// What came of sending a message.
public enum Sent: Hashable, Sendable {
    case posted(PostResult)
    case held
    case unconfirmed
    case refused(String)
}

/// One chat of a factory: what's written in it, what's being written, and
/// what you wrote that isn't there yet. The factory's store reads and sends
/// for it.
@MainActor @Observable
public final class ChatStore {
    public let talk: Talk
    /// What's written here as far as it's read, the oldest first, with no
    /// hole in it.
    public private(set) var messages: [MessageInfo] = []
    public private(set) var hasOlder = false
    private var wasRead = false
    public internal(set) var problem: String?
    /// The replies being written, in the order they began. One of a run
    /// that was stopped stays, as nothing else has its words.
    public private(set) var replies: [Reply] = []
    public private(set) var outgoing: [Outgoing] = []
    /// What you're writing here.
    public var draft = ""
    /// What Forge says comes of a message, by its id: `developer reads it
    /// when its run ends`.
    public private(set) var notes: [String: String] = [:]
    /// When you stopped a run from here, by its id.
    public internal(set) var stopped: [String: Int] = [:]
    /// The page before the first message, while it's read.
    var readingOlder: Task<OlderPage, Never>?
    public var isReadingOlder: Bool { readingOlder != nil }

    /// Runs that ended, whose replies go once the chat is read again.
    @ObservationIgnored var ending: Set<String> = []
    /// The replies whose message is there: a piece that comes late is
    /// dropped.
    @ObservationIgnored private var whole: Set<String> = []
    /// Where the replies stand that were seen as they were written.
    private var spots: [String: Spot] = [:]
    /// What's sent last: the next waits for it.
    @ObservationIgnored var sending: Task<Sent, Never>?
    @ObservationIgnored private let outbox: Outbox

    init(_ talk: Talk, outbox: Outbox = Outbox()) {
        (self.talk, self.outbox) = (talk, outbox)
    }

    /// Whether the first read is over, however it went.
    public var isSettled: Bool { wasRead || problem != nil }
    /// Whether what's here came from the Mac.
    var isRead: Bool { wasRead }

    /// Them and the replies being written, in the order they're shown.
    public var words: ChatWords {
        ChatWords(messages, writing: replies.map { ($0.id, $0.runId) }, spots: spots)
    }

    // MARK: What the Mac says

    /// The newest messages. Where they don't reach what was there, that
    /// goes: what's between isn't known.
    func take(newest: [MessageInfo], limit: Int) {
        let isWhole = newest.count < limit
        let first = newest.first?.seq ?? 0
        let meets = messages.last.map { $0.seq >= first } ?? false
        let kept = meets && !isWhole ? messages.filter { $0.seq < first } : []
        hasOlder = !isWhole && (kept.isEmpty || hasOlder)
        messages = kept + newest
        wasRead = true
        came(newest)
    }

    func take(older: [MessageInfo], limit: Int) {
        let first = messages.first?.seq ?? .max
        messages = older.filter { $0.seq < first } + messages
        hasOlder = older.count >= limit
    }

    /// Only notice metadata changes here, not the history boundary or the
    /// identity/position of any message the person is reading.
    func refreshNotices(from page: [MessageInfo]) {
        let byId = Dictionary(page.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        for at in messages.indices where messages[at].approval != nil {
            if let fresh = byId[messages[at].id] { messages[at].ended = fresh.ended }
        }
    }

    /// The Mac took a message of yours, into this chat.
    func take(posted message: MessageInfo, note: String?) {
        if let note { notes[message.id] = note }
        // Unread, it comes with the rest.
        guard wasRead, !messages.contains(where: { $0.seq == message.seq }) else { return }
        messages.append(message)
        messages.sort { $0.seq < $1.seq }
    }

    private func came(_ messages: [MessageInfo]) {
        if let last = messages.last?.seq {
            for (id, spot) in spots where spot.isOpen { spots[id] = spot.closed(after: last) }
        }
        for message in messages {
            if let run = message.runId, let reply = message.reply {
                whole.insert(Reply.id(run, reply))
            }
        }
        replies.removeAll { whole.contains($0.id) }
    }

    /// A piece of a reply. Whether it's the reply's first.
    func take(_ delta: RunDelta) -> Bool {
        let id = Reply.id(delta.runId, delta.reply)
        guard !whole.contains(id) else { return false }
        if let at = replies.firstIndex(where: { $0.id == id }) {
            replies[at].text += delta.text
            return false
        }
        // One that began before anything was read stands after all that was.
        spots[id] = Spot(after: messages.last?.seq ?? .max, place: spots.count + 1)
        replies.append(
            Reply(
                run: delta.run, runId: delta.runId, number: delta.reply, bot: delta.bot,
                text: delta.text))
        return true
    }

    /// The runs that ended write no more. What a stopped one had written
    /// stays.
    func forget(_ runs: [RunSummary]) {
        for run in runs where ending.remove(run.id) != nil && run.status != .known(.cancelled) {
            replies.removeAll { $0.runId == run.id }
        }
    }

    // MARK: What you wrote

    /// What was here when the app was ended.
    func finds(_ kept: [Outgoing]) { outgoing += kept }

    /// A new one, on disk before anything is sent. One that couldn't be kept
    /// is here all the same, and says so.
    func writes(_ message: Outgoing) -> Bool {
        outgoing.append(message)
        return keeps(message)
    }

    func change(_ id: Outgoing.ID, to state: Outgoing.State) {
        guard let at = outgoing.firstIndex(where: { $0.id == id }) else { return }
        outgoing[at].state = state
        // If it can't be written, what's there says that it was sent, and it
        // goes again by the same id: the Mac does it once.
        if state != .going { try? outbox.keep(outgoing[at], of: talk) }
    }

    /// It's being sent, which is on disk before it is. Gives by what the Mac
    /// knows it, and whether this is its first try. None if it isn't here
    /// any more, or couldn't be kept.
    func sends(_ id: Outgoing.ID, at now: Int) -> (request: UUID, isFirst: Bool)? {
        guard let at = outgoing.firstIndex(where: { $0.id == id }) else { return nil }
        let request = outgoing[at].request
        guard outgoing[at].firstSent == nil else {
            // What's there already says when that was, and the same id.
            try? outbox.keep(outgoing[at], of: talk)
            return (request, false)
        }
        outgoing[at].firstSent = now
        guard keeps(outgoing[at]) else {
            outgoing[at].firstSent = nil
            return nil
        }
        return (request, true)
    }

    /// Its first try never left the phone.
    func neverSent(_ id: Outgoing.ID) {
        guard let at = outgoing.firstIndex(where: { $0.id == id }) else { return }
        outgoing[at].firstSent = nil
    }

    /// Nothing is tried any more for now.
    func rests(_ id: Outgoing.ID) -> Sent {
        guard let message = outgoing.first(where: { $0.id == id }) else { return .held }
        change(id, to: message.resting)
        return message.resting == .held ? .held : .unconfirmed
    }

    /// The next try is another message to the Mac.
    func renew(_ id: Outgoing.ID) {
        guard let at = outgoing.firstIndex(where: { $0.id == id }) else { return }
        (outgoing[at].request, outgoing[at].firstSent) = (UUID(), nil)
    }

    /// The Mac has it.
    func arrived(_ id: Outgoing.ID) {
        outgoing.removeAll { $0.id == id }
        try? outbox.remove(id)
    }

    /// Takes back one that isn't on its way. It stays while its file does, or
    /// it would be back at the next start.
    public func delete(_ id: Outgoing.ID) {
        guard let message = outgoing.first(where: { $0.id == id }), message.state != .going,
            (try? outbox.remove(id)) != nil
        else { return }
        outgoing.removeAll { $0.id == id }
    }

    /// Its project was deleted: what you wrote here is for nobody, and never
    /// goes to one that gets the same name. One on its way isn't kept again.
    func letsGoOfWhatYouWrote() {
        for message in outgoing { try? outbox.remove(message.id) }
        outgoing = []
    }

    nonisolated static let notKept = "This couldn't be saved here, so it wasn't sent."

    private func keeps(_ message: Outgoing) -> Bool {
        do {
            try outbox.keep(message, of: talk)
            return true
        } catch {
            guard let at = outgoing.firstIndex(where: { $0.id == message.id }) else { return false }
            outgoing[at].state = .refused(Self.notKept)
            return false
        }
    }
}
