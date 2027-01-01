import ForgeStore
import ForgeWire

/// The existing factory result window can prove completeness only when it
/// is shorter than its limit. Never call a saturated window "All N".
@MainActor enum PhoneResultList {
    static func project(_ name: String, in store: FactoryStore) -> [ResultInfo] {
        (store.shelf.results.value ?? [])
            .filter { $0.project == name && store[card: $0.card].value?.card.isDone == true }
            .sorted { ($0.atMs, $0.card) > ($1.atMs, $1.card) }
    }

    static func isComplete(_ project: String, in store: FactoryStore) -> Bool {
        guard let results = store.shelf.results.value, results.count < ResultsParams.maximum else { return false }
        return results.filter { $0.project == project }.allSatisfy { store[card: $0.card].value != nil }
    }

    static func needs(_ project: String, in store: FactoryStore) -> Set<Need> {
        Set((store.shelf.results.value ?? []).filter { $0.project == project }.map { Need.card($0.card) })
            .union([.bots, .results])
    }
}
