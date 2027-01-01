import ForgeStore
import ForgeText
import ForgeWire
import Foundation
import Observation

/// The way back to a message of yours: a bounded search in one chat, and the
/// whole jump to what it found. The jump holds the chat until its message
/// stands at the top, and not a moment longer.
@MainActor @Observable
final class PreviousMessage {
    enum State: Equatable {
        case idle, looking, none
        case more(Int)
        case failed(String)

        /// What came of it, as it's shown and read out.
        var words: String? {
            switch self {
            case .idle: nil
            case .looking: String(localized: "Looking for your previous message")
            case .none: String(localized: "No earlier message of yours here.")
            case .more(let count):
                String(localized: "None in \(count.formatted(.number.locale(Forges.english))) older messages.")
            case .failed(let why): why
            }
        }
    }

    static let description = "card description"
    /// A long one is laid out in pieces, a bot's and yours.
    static func description(piece: Int) -> String {
        piece == 0 ? description : "\(description) \(piece)"
    }
    /// How many older pages one tap reads.
    private static let mostPages = 5

    private(set) var state = State.idle
    private(set) var candidate: String?
    /// Where the jump goes, until it's there.
    private(set) var destination: String?
    /// Where the last jump ended, until the chat is scrolled away from it.
    private(set) var landed: String?
    /// Whether the button's lane is reserved. It stays while you browse, so
    /// that nothing moves when the button goes.
    private(set) var hasLane = false
    private var order = ChatOrder()
    /// Predecessors change with history, never with the scroll offset.
    @ObservationIgnored private var indices: [String: Int] = [:]
    @ObservationIgnored private var earlier: [String?] = []
    @ObservationIgnored private var first: VisibleRow?
    @ObservationIgnored private var job: Task<Void, Never>?
    @ObservationIgnored private var generation = 0
    /// Keep the requested message, not just its current row: completion can
    /// fold that row into a later reply while the measured jump is pending.
    @ObservationIgnored private var requested: MessageInfo?
    @ObservationIgnored private var showing: ((MessageInfo) -> String)?

    var isBusy: Bool { state == .looking || destination != nil }
    /// Results keep automatic top paging out until a deliberate scroll.
    var ownsPaging: Bool { state != .idle || destination != nil || landed != nil }

    /// The destination, once its row is there.
    var ready: String? { destination.flatMap { order.rows.contains($0) ? $0 : nil } }

    // MARK: Where the chat stands

    func laysOut(_ order: ChatOrder) {
        guard self.order != order else { return }
        indices.removeAll(keepingCapacity: true)
        earlier.removeAll(keepingCapacity: true)
        var last: String?
        for (index, id) in order.rows.enumerated() {
            indices[id] = index
            earlier.append(last)
            if order.yours.contains(id) { last = id }
        }
        earlier.append(last)
        self.order = order
        if destination != nil, let requested, let showing {
            destination = showing(requested)
        }
        updateCandidate()
    }

    func sees(_ first: VisibleRow?) {
        self.first = first
        // Whoever moved the chat, the jump is over.
        if let first, let landed, first != VisibleRow(id: landed) { self.landed = nil }
        updateCandidate()
    }

    func keepsLane(browses: Bool, hasOlder: Bool) {
        let isKept = browses && (hasLane || candidate != nil || hasOlder || state != .idle)
        if hasLane != isKept { hasLane = isKept }
    }

    private func updateCandidate() {
        var found: String?
        if let first, var before = indices[first.id] {
            if first.startsAbove { before += 1 }
            // A second tap goes on from here even before the viewport has
            // told where it stands.
            if let landed, let at = indices[landed] { before = min(before, at) }
            found = earlier[before]
        }
        if candidate != found { candidate = found }
    }

    // MARK: The search

    /// What a card asks for comes after all messages, so after those that
    /// aren't read yet.
    private func isNext(_ candidate: String, in chat: ChatStore) -> Bool {
        candidate != Self.description || !chat.hasOlder
    }

    func canFind(in chat: ChatStore, isConnected: Bool) -> Bool {
        candidate.map { isNext($0, in: chat) } ?? false || chat.hasOlder && isConnected
    }

    /// An older page comes into the chat `once` that's back.
    func find(in store: FactoryStore, talk: Talk, once isReady: @escaping () async -> Void) {
        let chat = store.chat(talk)
        guard !isBusy, canFind(in: chat, isConnected: store.isConnected) else { return }
        if let candidate, isNext(candidate, in: chat) {
            destination = candidate
            return
        }
        state = .looking
        let ticket = generation
        job = Task { [weak self] in await self?.search(in: store, talk: talk, ticket, once: isReady) }
    }

    /// A receipt names one exact message. The same measured jump is used,
    /// but never substitute a nearby message if history couldn't be read.
    func find(
        message id: String, in store: FactoryStore, talk: Talk,
        showing: @escaping (MessageInfo) -> String = { $0.authorKind == .known(.bot) ? $0.replyId : $0.id },
        once isReady: @escaping () async -> Void
    ) {
        cancel()
        let chat = store.chat(talk)
        self.showing = showing
        if let message = chat.messages.first(where: { $0.id == id }) {
            requested = message
            return finds(showing(message))
        }
        state = .looking
        let ticket = generation
        job = Task { [weak self] in
            for _ in 0..<Self.mostPages {
                let page = await store.readOlder(in: talk, quietly: true, once: isReady)
                guard let self, generation == ticket else { return }
                if case .failed(let why) = page { state = .failed(why); return }
                if case .cancelled = page { state = .idle; return }
                if let message = chat.messages.first(where: { $0.id == id }) {
                    requested = message
                    finds(showing(message))
                    return
                }
                if !chat.hasOlder { break }
            }
            guard let self, generation == ticket else { return }
            state = .failed(String(localized: "This message couldn't be found in the chat."))
        }
    }

    private func search(
        in store: FactoryStore, talk: Talk, _ ticket: Int, once isReady: @escaping () async -> Void
    ) async {
        let chat = store.chat(talk)
        var count = 0
        for _ in 0..<Self.mostPages {
            let before = chat.messages.first?.seq ?? 0
            let page = await store.readOlder(in: talk, quietly: true, once: isReady)
            guard generation == ticket else { return }
            switch page {
            case .cancelled: return state = .idle
            case .failed(let words): return state = .failed(words)
            case .ended: break
            case .read(let added): count += added
            }
            if let found = chat.messages.last(where: { $0.seq < before && $0.authorKind == .known(.you) }) {
                return finds(found.id)
            }
            if !chat.hasOlder {
                if candidate == Self.description { return finds(Self.description) }
                return state = .none
            }
        }
        state = .more(count)
    }

    private func finds(_ id: String) {
        destination = id
        state = .idle
    }

    // MARK: The jump

    /// Starts for the destination once its row is there. Without room to
    /// read there's none, and room that comes back doesn't start one either.
    func goes(in scroll: ChatScroll, isReadable: Bool) {
        guard let id = ready else { return }
        guard isReadable else { return cancel() }
        let ticket = generation
        scroll.onMeasure = { [weak self, weak scroll] measured in
            guard let scroll else { return }
            guard let self, generation == ticket, destination == id else {
                return scroll.endsJump()
            }
            guard measured == nil || measured == id else { return }
            if scroll.hasArrived(at: id) {
                scroll.lands()
                lands(on: id)
            } else {
                scroll.alignMessage(id)
            }
        }
        if scroll.hasArrived(at: id) {
            scroll.lands()
            lands(on: id)
        } else {
            scroll.seek(id, in: order.groups[id])
        }
    }

    func lands(on id: String) {
        landed = id
        destination = nil
        requested = nil
        showing = nil
        state = .idle
        updateCandidate()
    }

    /// Ends the search and the jump, whichever goes on. Even a page whose
    /// transport doesn't honor cancellation then leads nowhere.
    func cancel() {
        generation += 1
        job?.cancel()
        job = nil
        state = .idle
        destination = nil
        requested = nil
        showing = nil
        landed = nil
        updateCandidate()
    }

    func settled() async { await job?.value }
}
