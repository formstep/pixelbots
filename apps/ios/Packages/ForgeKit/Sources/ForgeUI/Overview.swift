import ForgeStore
import ForgeText

extension Need {
    /// Facts used by the combined bots timeline and the shared question queue.
    static let ofActivity: Set<Need> = [.runs, .routines, .usage]
}

extension FactoryStore {
    func overview(at moment: Moment) -> Overview {
        Overview(runs: runs.value ?? [], routines: routines.value, usage: usage.value, at: moment)
    }
}
