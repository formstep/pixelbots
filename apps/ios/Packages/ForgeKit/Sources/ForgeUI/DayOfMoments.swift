import ForgeText
import ForgeWire

/// Shared timeline data retained for the iPhone's Activity screen.
struct DayOfMoments: Hashable {
    let name: String
    let moments: [Moments]
}

extension Seen {
    func timeline(of runs: [RunSummary]) -> [DayOfMoments] {
        let now = runs.filter { $0.isActive && $0.standing != .known(.asksYou) }
            .sorted { $0.number < $1.number }.map { Moments(now: $0, self) }
        let past = Happenings(runs: runs, store.leader, at: moment).days
        return (now.isEmpty ? [] : [DayOfMoments(name: "Now", moments: now)])
            + past.map { DayOfMoments(name: $0.name, moments: $0.events.map(Moments.init)) }
    }

    func title(of run: RunSummary) -> String {
        switch Work(run, store.leader) {
        case .card(let number, let title): title ?? "#\(number)"
        case .words(let words): words
        }
    }
}
