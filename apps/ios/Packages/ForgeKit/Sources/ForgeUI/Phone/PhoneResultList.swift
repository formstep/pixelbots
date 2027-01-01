import ForgeStore
import ForgeWire

/// Project-scoped replies are already accepted work. Their total is not
/// inferred from the factory's bounded newest-results window.
@MainActor enum PhoneResultList {
    static func project(_ name: String, in store: FactoryStore) -> [ResultInfo] {
        store.shelf[results: name, before: nil].value?.results ?? []
    }

    static func isComplete(_ project: String, in store: FactoryStore) -> Bool {
        store.shelf[results: project, before: nil].value?.next == nil
            && store.shelf[results: project, before: nil].value != nil
    }

    static func needs(_ project: String, in store: FactoryStore) -> Set<Need> {
        [.bots, .projectResults(project, before: nil)]
    }
}
