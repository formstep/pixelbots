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
            return .refused(project: project, why: Self.whyItStays(error))
        }
    }

    /// Deletes a project for good, and reads the projects again whatever came
    /// of it. Gives what to say unless it's gone.
    func delete(project: String) async -> Deletion? {
        guard let link = link as? any DeskLink else { return .failed(Unanswered.noWay.said) }
        defer { ask(.projects) }
        do {
            let its = ProjectDeleteParams(factory: id, name: project)
            _ = try await link.call(.projectDelete, Wire.encode(its))
            return nil
        } catch LinkError.noAnswer, LinkError.cut, LinkError.unreadable {
            // forged has it, and commits what's in every card's copy first.
            return .unknown(project: project)
        } catch {
            return .failed(Self.whyItStays(error))
        }
    }

    private static func whyItStays(_ error: any Error) -> String {
        if case LinkError.refused(let refusal) = error, let why = refusal.whyAProjectStays { return why }
        return words(for: error) ?? notReached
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
        if let said = await store.delete(project: what.name) { asked = said }
    }
}
