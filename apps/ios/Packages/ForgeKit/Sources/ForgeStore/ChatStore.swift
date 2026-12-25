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

    /// Where what's written in it goes.
    public var place: String? {
        switch self {
        case .lead: Leader.everyones
        case .project(let name): name
        case .card(let number): "#\(number)"
        case .bot: nil
        }
    }

    /// The places on the wire it's read from.
    func places(_ leader: Leader) -> [String] {
        switch (self, leader) {
        // Until card #127 the lead's chat is two (`Leader.isChat`).
        case (.lead, .bot(let lead)): [Leader.everyones, "@\(lead.id)"]
        case (.bot(let id), _): ["@\(id)"]
        default: [place].compactMap(\.self)
        }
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

    /// Also what tells the Mac one try from another message.
    public let id: UUID
    public let text: String
    public internal(set) var state: State
}

/// What came of sending a message.
public enum Sent: Hashable, Sendable {
    case posted(PostResult)
    case held
    case unconfirmed
    case refused(String)
    /// It was deleted before its turn.
    case deleted
}

/// One chat of a factory: what's written in it, what's being written, and
/// what you wrote that isn't there yet. The factory's store reads and sends
/// for it.
@MainActor @Observable
public final class ChatStore {
    /// What's read of one place, the oldest first, with no hole in it.
    struct Page {
        var messages: [MessageInfo] = []
        var hasOlder = false
    }

    public let talk: Talk
    private(set) var pages: [String: Page] = [:]
    public internal(set) var problem: String?
    /// The replies being written, in the order they began. One of a run
    /// that was stopped stays, as nothing else has its words.
    public private(set) var replies: [Reply] = []
    public internal(set) var outgoing: [Outgoing] = []
    /// What you're writing here.
    public var draft = ""
    /// What Forge says comes of a message, by its id: `developer reads it
    /// when its run ends`.
    public private(set) var notes: [String: String] = [:]
    /// When you stopped a run from here, by its id.
    public internal(set) var stopped: [String: Int] = [:]
    public internal(set) var isReadingOlder = false

    /// Runs that ended, whose replies go once the chat is read again.
    @ObservationIgnored var ending: Set<String> = []
    /// The replies whose message is there: a piece that comes late is
    /// dropped.
    @ObservationIgnored private var whole: Set<String> = []
    /// Where the replies stand that were seen as they were written.
    private var spots: [String: Spot] = [:]
    /// What's sent last: the next waits for it.
    @ObservationIgnored var sending: Task<Sent, Never>?

    init(_ talk: Talk) {
        self.talk = talk
    }

    /// Whether the first read is over, however it went.
    public var isSettled: Bool { !pages.isEmpty || problem != nil }

    /// The oldest message of the first read, by its number. Those before it
    /// come as you scroll up.
    public private(set) var opensAt = 0

    /// What's written here, the oldest first. Where one place's older
    /// messages aren't read yet, the other's from before those wait too, or
    /// there'd be a hole nobody sees.
    public var messages: [MessageInfo] {
        let from = pages.values.filter(\.hasOlder).compactMap { $0.messages.first?.seq }.max() ?? 0
        return pages.values.flatMap(\.messages).filter { $0.seq >= from }.sorted { $0.seq < $1.seq }
    }

    /// Them and the replies being written, in the order they're shown.
    public var words: ChatWords {
        ChatWords(messages, writing: replies.map { ($0.id, $0.runId) }, spots: spots)
    }

    public var hasOlder: Bool { pages.values.contains(where: \.hasOlder) }

    /// The place whose older messages come next, and what they come before.
    var older: (place: String, before: Int)? {
        let open = pages.compactMap { place, page in
            page.hasOlder ? page.messages.first.map { (place: place, before: $0.seq) } : nil
        }
        return open.max { $0.before < $1.before }
    }

    // MARK: What the Mac says

    /// The newest messages of a place. Where they don't reach what was
    /// there, that goes: what's between isn't known.
    func take(newest messages: [MessageInfo], of place: String, limit: Int) {
        let isFirst = pages[place] == nil
        let had = pages[place] ?? Page()
        let isWhole = messages.count < limit
        let first = messages.first?.seq ?? 0
        let meets = had.messages.last.map { $0.seq >= first } ?? false
        if isWhole {
            pages[place] = Page(messages: messages)
        } else {
            let kept = meets ? had.messages.filter { $0.seq < first } : []
            pages[place] = Page(
                messages: kept + messages, hasOlder: kept.isEmpty || had.hasOlder)
        }
        if isFirst || !meets { opensAt = self.messages.first?.seq ?? 0 }
        came(messages)
    }

    func take(older messages: [MessageInfo], of place: String, limit: Int) {
        var page = pages[place] ?? Page()
        let first = page.messages.first?.seq ?? .max
        page.messages = messages.filter { $0.seq < first } + page.messages
        page.hasOlder = messages.count >= limit
        pages[place] = page
    }

    /// The Mac took a message of yours, into this chat.
    func take(posted message: MessageInfo, note: String?) {
        if let note { notes[message.id] = note }
        // Unread, it comes with the rest.
        guard var page = pages[message.channel],
            !page.messages.contains(where: { $0.seq == message.seq })
        else { return }
        page.messages.append(message)
        page.messages.sort { $0.seq < $1.seq }
        pages[message.channel] = page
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

    func change(_ id: Outgoing.ID, to state: Outgoing.State) {
        guard let at = outgoing.firstIndex(where: { $0.id == id }) else { return }
        outgoing[at].state = state
    }

    /// Takes back one that isn't on its way.
    public func delete(_ id: Outgoing.ID) {
        outgoing.removeAll { $0.id == id && $0.state != .going }
    }
}
