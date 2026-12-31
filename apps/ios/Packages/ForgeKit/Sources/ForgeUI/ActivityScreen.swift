import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// What goes on in the factory: who works now, and what happened, day by day
/// (docs/spec-ios.md §5.9). The Mac app and the iPhone app tell the same.
struct ActivityScreen: View {
    let session: Session
    let store: FactoryStore
    let tab: Tabs

    @Environment(\.isDesk) private var isDesk

    /// Whether each of what it's made of is there, or won't come: a part that
    /// came later would push the others down.
    private var isRead: Bool {
        store.runs.isSettled && store.routines.isSettled && store.usage.isSettled
            && store.bots.isSettled && store.projects.isSettled
    }

    private var problems: [String?] {
        [
            store.runs.problem, store.routines.problem, store.usage.problem, store.bots.problem,
            store.projects.problem,
        ]
    }

    var body: some View {
        Page(
            session, store, tab, needs: Need.ofActivity.union([.bots, .projects]),
            writer: Writer(store, .page(from: "from factory")),
            problems: problems, isRead: isRead, hasPrompt: isDesk
        ) { _ in
        } content: { seen in
            if isDesk {
                DeskActivity(store: store, seen: seen)
            } else {
                PhoneActivity(store: store, seen: seen)
            }
        }
    }
}

extension Need {
    /// What Activity is made of. A tab's first screen reads it too: the
    /// factory's menu says how much of it needs a look.
    static let ofActivity: Set<Need> = [.runs, .routines, .usage]
}

extension FactoryStore {
    func overview(at moment: Moment) -> Overview {
        Overview(
            runs: runs.value ?? [], routines: routines.value, usage: usage.value, at: moment)
    }
}
