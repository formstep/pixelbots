import ForgeLink
import ForgeText
import ForgeWire
import Observation

extension FactoryStore {
    /// What would go with a project, or why it can't be deleted now.
    func deletion(of project: String) async -> Deletion {
        guard let link = link as? any DeskLink else {
            return .refused(project: project, why: Unanswered.noWay.said)
        }
        do {
            let its = ProjectDeleteParams(factory: id, name: project)
            return .goes(try await link.call(.projectDeletion, its))
        } catch {
            return .refused(project: project, why: Self.words(for: error) ?? Self.notReached)
        }
    }

    /// Deletes a project for good. Gives what to say if it didn't work.
    func delete(project: String) async -> String? {
        await change(.projectDelete, ProjectDeleteParams(factory: id, name: project), then: .projects)
    }
}

/// A project on its way out, in the Mac app: what goes with it is said, and
/// only your yes to that deletes it (ADR 71).
@MainActor @Observable
public final class Deleting {
    /// What the dialog says, while there is one.
    public var asked: Deletion?
    @ObservationIgnored private var store: FactoryStore?
    @ObservationIgnored private var isBusy = false

    public init() {}

    /// Asks forged what would go. Another one asked for meanwhile isn't taken.
    public func ask(_ project: String, in store: FactoryStore) async {
        guard !isBusy, asked == nil else { return }
        isBusy = true
        defer { isBusy = false }
        self.store = store
        asked = await store.deletion(of: project)
    }

    /// You said yes to what was said of it.
    public func delete(_ what: ProjectDeletion) async {
        guard !isBusy, let store else { return }
        isBusy = true
        defer { isBusy = false }
        if let why = await store.delete(project: what.name) { asked = .failed(why) }
    }
}
