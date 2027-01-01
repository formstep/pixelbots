import ForgeWire
import Foundation
import Observation

/// How you put the projects on this phone: which are pinned, and in what
/// order. Nobody else sees it, and the Mac isn't told.
@MainActor @Observable
final class ProjectOrder {
    enum Part: String, Hashable, Sendable {
        case pinned, others
    }

    /// One factory's, by project name. A name that isn't there any more stays
    /// until the next change, as a list that failed to load must lose none.
    private struct Kept: Codable {
        var pinned: [String] = []
        /// Empty until you move one: then they come as the Mac has them.
        var others: [String] = []
    }

    @ObservationIgnored private let defaults: UserDefaults
    private var kept: [String: Kept] = [:]

    init(keptIn defaults: UserDefaults = .standard) { self.defaults = defaults }

    private static func key(_ factory: String) -> String { "projects.\(factory)" }

    /// Reads what was kept. It's told of each factory before that's shown.
    func open(_ factory: String) {
        guard kept[factory] == nil else { return }
        kept[factory] = defaults.data(forKey: Self.key(factory))
            .flatMap { try? JSONDecoder().decode(Kept.self, from: $0) } ?? Kept()
    }

    func isPinned(_ project: String, in factory: String) -> Bool {
        kept[factory]?.pinned.contains(project) == true
    }

    /// The pinned ones of all there are, and the others of those that are busy.
    func sorted(_ part: Part, all: [ProjectInfo], busy: [ProjectInfo], in factory: String) -> [ProjectInfo] {
        let its = kept[factory] ?? Kept()
        switch part {
        case .pinned:
            return its.pinned.compactMap { name in all.first { $0.name == name } }
        case .others:
            let free = busy.filter { !its.pinned.contains($0.name) }
            let moved = its.others.compactMap { name in free.first { $0.name == name } }
            // A project that's new since comes first, where it's seen.
            return free.filter { !its.others.contains($0.name) } + moved
        }
    }

    func pin(_ project: String, _ isPinned: Bool, in factory: String) {
        change(factory) { its in
            its.pinned.removeAll { $0 == project }
            if isPinned { its.pinned.append(project) }
        }
    }

    /// Puts `names` where you dropped them: before `next`, or last. `shown`
    /// is the part as it stood.
    func move(_ names: [String], to part: Part, before next: String?, shown: [String], in factory: String) {
        var order = shown.filter { !names.contains($0) }
        order.insert(contentsOf: names, at: next.flatMap(order.firstIndex) ?? order.endIndex)
        change(factory) { its in
            its.pinned.removeAll { names.contains($0) }
            switch part {
            case .pinned: its.pinned = order
            case .others: its.others = order
            }
        }
    }

    private func change(_ factory: String, _ change: (inout Kept) -> Void) {
        open(factory)
        change(&kept[factory, default: Kept()])
        defaults.set(try? JSONEncoder().encode(kept[factory]), forKey: Self.key(factory))
    }
}
