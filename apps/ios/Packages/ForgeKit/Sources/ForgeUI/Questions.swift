import Observation

/// Asks and work that needs a look share one queue, but never an id space.
enum QuestionID: Hashable {
    case ask(Int)
    case run(Int)
}

/// Session-only navigation. Arrival never interrupts writing, and Later is
/// not a stored answer. The apps share this independently of their chrome.
@MainActor @Observable
final class Questions {
    private(set) var ids: [QuestionID] = []
    private var selected: QuestionID?
    private var requested: QuestionID?
    private var isLater = false
    private var isOpen = false
    private(set) var receipts: [QuestionReceipt] = []

    func record(_ words: String, ask: Int, after: String? = nil, doneCard: Int? = nil) {
        guard !receipts.contains(where: { $0.id == ask }) else { return }
        receipts.append(QuestionReceipt(id: ask, words: words, after: after, doneCard: doneCard))
    }

    var shown: QuestionID? { isOpen ? selected : nil }
    var index: Int? { selected.flatMap { ids.firstIndex(of: $0) } }
    var position: String { "\((index ?? 0) + 1) of \(ids.count)" }

    func update(_ now: [QuestionID], isWriting: Bool) {
        let before = ids
        let at = index ?? 0
        ids = now
        if let requested, now.contains(requested) {
            selected = requested
            self.requested = nil
            isOpen = true
            return
        }
        if selected.map({ !now.contains($0) }) ?? true {
            selected = now.isEmpty ? nil : now[min(at, now.count - 1)]
        }
        if now.isEmpty { isOpen = false }
        if !isLater, !isWriting, now.contains(where: { !before.contains($0) }) { isOpen = true }
    }

    func open(_ id: QuestionID? = nil) {
        isOpen = true
        if let id {
            requested = id
            if ids.contains(id) { selected = id; requested = nil }
        } else {
            selected = selected ?? ids.first
        }
    }

    func later() { isLater = true; isOpen = false }

    func move(_ step: Int) {
        guard let index, ids.indices.contains(index + step) else { return }
        selected = ids[index + step]
    }
}
