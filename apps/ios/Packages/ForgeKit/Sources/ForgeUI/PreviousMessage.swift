import ForgeStore
import Observation

/// A deliberate, bounded search in one chat. Paging never implies a
/// landing: the screen consumes a destination only after its row exists.
@MainActor @Observable
final class PreviousMessage {
    enum State: Equatable {
        case idle, looking, none
        case more(Int)
        case failed(String)
    }

    static let description = "card description"
    private(set) var state = State.idle
    private(set) var candidate: String?
    private(set) var destination: String?
    private(set) var landed: String?
    @ObservationIgnored private var rows: [String] = []
    @ObservationIgnored private var yours: Set<String> = []
    @ObservationIgnored private var first: String?
    @ObservationIgnored private var startsAbove = false
    @ObservationIgnored private var job: Task<Void, Never>?
    @ObservationIgnored private var generation = 0

    var isBusy: Bool { state == .looking || destination != nil }
    /// Results keep automatic top paging out until a deliberate scroll.
    var ownsPaging: Bool { state != .idle || destination != nil || landed != nil }

    func sees(_ rows: [String], yours: Set<String>, first: String?, startsAbove: Bool) {
        (self.rows, self.yours, self.first, self.startsAbove) = (rows, yours, first, startsAbove)
        updateCandidate()
    }

    private func updateCandidate() {
        guard let first, var before = rows.firstIndex(of: first) else {
            candidate = nil
            return
        }
        if startsAbove { before += 1 }
        if let landed, let at = rows.firstIndex(of: landed) { before = min(before, at) }
        candidate = rows.prefix(before).last { yours.contains($0) }
    }

    /// Keep a second tap strictly before this target even before geometry
    /// has finished reporting the new viewport.
    func lands(on id: String) {
        landed = id
        destination = nil
        state = .idle
        updateCandidate()
    }

    func find(in store: FactoryStore, talk: Talk) {
        guard !isBusy else { return }
        let chat = store.chat(talk)
        if let candidate, candidate != Self.description || !chat.hasOlder {
            destination = candidate
            return
        }
        guard chat.hasOlder, store.isConnected else { return }
        state = .looking
        let ticket = generation
        job = Task { [weak self] in
            guard let self else { return }
            defer { if generation == ticket { job = nil } }
            var (pages, count) = (0, 0)
            while pages < 5 {
                guard generation == ticket, !Task.isCancelled else { return }
                let before = chat.messages.first?.seq ?? 0
                let result = await store.readOlder(in: talk, quietly: true)
                guard generation == ticket, !Task.isCancelled else { return }
                switch result {
                case .busy:
                    // A top read already in flight is allowed to finish,
                    // never duplicated or counted as this search's page.
                    do { try await Task.sleep(for: .milliseconds(20)) } catch { return }
                    if let found = chat.messages.last(where: { $0.seq < before && $0.authorKind == .known(.you) }) {
                        destination = found.id
                        state = .idle
                        return
                    }
                    continue
                case .cancelled:
                    state = .idle
                    return
                case .failed(let words):
                    state = .failed(words)
                    return
                case .ended: break
                case .read(let added):
                    pages += 1
                    count += added
                    if let found = chat.messages.last(where: { $0.seq < before && $0.authorKind == .known(.you) }) {
                        destination = found.id
                        state = .idle
                        return
                    }
                }
                if !chat.hasOlder {
                    if candidate == Self.description { destination = Self.description; state = .idle }
                    else { state = .none }
                    return
                }
            }
            state = .more(count)
        }
    }

    /// Scrolling, To newest and leaving all invalidate even a page whose
    /// transport does not honor cancellation.
    func cancel() {
        generation += 1
        job?.cancel()
        job = nil
        state = .idle
        destination = nil
        landed = nil
        updateCandidate()
    }

    func settled() async { await job?.value }
}
