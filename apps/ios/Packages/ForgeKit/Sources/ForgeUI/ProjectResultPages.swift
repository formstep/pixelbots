import ForgeStore
import ForgeWire

/// Explicit paging belongs to the page, and survives a push over it.
/// Re-reading a cursor cannot duplicate a work tile.
struct ProjectResultPages {
    private(set) var cursors: [ResultCursor?] = [nil]

    mutating func more(_ cursor: ResultCursor) {
        if !cursors.contains(cursor) { cursors.append(cursor) }
    }

    func needs(_ project: String) -> Set<Need> {
        Set(cursors.map { .projectResults(project, before: $0) }).union([.bots])
    }

    @MainActor func results(_ project: String, in store: FactoryStore) -> [ResultInfo] {
        var seen: Set<Int> = []
        return cursors.flatMap { store.shelf[results: project, before: $0].value?.results ?? [] }
            .filter { seen.insert($0.card).inserted }
    }

    @MainActor func next(_ project: String, in store: FactoryStore) -> ResultCursor? {
        store.shelf[results: project, before: cursors.last ?? nil].value?.next
    }

    @MainActor func problems(_ project: String, in store: FactoryStore) -> [String?] {
        cursors.map { store.shelf[results: project, before: $0].problem }
    }
}
