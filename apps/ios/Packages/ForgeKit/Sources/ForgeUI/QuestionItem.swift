import ForgeStore
import ForgeText
import ForgeWire

/// The oldest item first, including work that needs a look without an ask.
enum QuestionItem: Identifiable {
    case ask(ApprovalInfo)
    case work(LeftRun)

    var id: QuestionID {
        switch self {
        case .ask(let ask): .ask(ask.id)
        case .work(let left): .run(left.run.number)
        }
    }

    private var time: Int {
        switch self {
        case .ask(let ask): ask.createdAtMs
        case .work(let left): left.run.updatedAtMs
        }
    }

    @MainActor static func all(in store: FactoryStore) -> [Self] {
        let items = store.waitingAsks.map(Self.ask) + store.leftRuns.map(Self.work)
        return items.enumerated().sorted { ($0.element.time, $0.offset) < ($1.element.time, $1.offset) }
            .map(\.element)
    }
}
