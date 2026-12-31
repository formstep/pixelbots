import ForgeLink
import ForgeText
import ForgeWire
import Observation

extension FactoryStore {
    /// What would go with a project or a bot, or why it can't be deleted now.
    func deletion(of it: Deletable) async -> Deletion {
        guard let link = link as? any DeskLink else {
            return .refused(it, why: Unanswered.noWay.said)
        }
        do {
            return switch it {
            case .project(let name):
                .project(try await link.call(.projectDeletion, ProjectDeleteParams(factory: id, name: name)))
            case .bot(let bot):
                .bot(try await link.call(.botDeletion, BotDeleteParams(factory: id, bot: bot)))
            }
        } catch {
            return Self.references(it, error) ?? .refused(it, why: Self.whyItStays(it, error))
        }
    }

    /// Deletes it for good, and reads again what had it, whatever came of it.
    /// Gives what to say unless it's gone.
    func delete(_ it: Deletable) async -> Deletion? {
        guard let link = link as? any DeskLink else { return .failed(Unanswered.noWay.said) }
        defer {
            ask(.projects)
            if case .bot = it { ask(.bots) }
        }
        do {
            switch it {
            case .project(let name):
                let its = ProjectDeleteParams(factory: id, name: name)
                _ = try await link.call(.projectDelete, Wire.encode(its))
            case .bot(let bot):
                _ = try await link.call(.botDelete, Wire.encode(BotDeleteParams(factory: id, bot: bot)))
            }
            return nil
        } catch LinkError.noAnswer, LinkError.cut, LinkError.unreadable {
            // forged has it, and of a project commits what's in every card's
            // copy first.
            return .unknown(it)
        } catch {
            return Self.references(it, error) ?? .failed(Self.whyItStays(it, error))
        }
    }

    private static func references(_ it: Deletable, _ error: any Error) -> Deletion? {
        guard case .bot(let bot) = it, case LinkError.refused(let refusal) = error,
            refusal.inTheWay == .known(.references), let references = refusal.references
        else { return nil }
        return .referenced(bot, references)
    }

    private static func whyItStays(_ it: Deletable, _ error: any Error) -> String {
        if case LinkError.refused(let refusal) = error, let why = refusal.whyItStays(it) { return why }
        return words(for: error) ?? notReached
    }
}

/// A project or a bot on its way out, in the Mac app: what goes with it is
/// said, and only your yes to that deletes it (ADR 71).
@MainActor @Observable
public final class Deleting {
    /// What the dialog says, while there is one.
    public var asked: Deletion?
    @ObservationIgnored private var store: FactoryStore?
    @ObservationIgnored private var isBusy = false

    public init() {}

    /// Asks forged what would go. Another one asked for meanwhile isn't taken.
    public func ask(_ it: Deletable, in store: FactoryStore) async {
        guard !isBusy, asked == nil else { return }
        isBusy = true
        defer { isBusy = false }
        self.store = store
        asked = await store.deletion(of: it)
    }

    /// You said yes to what was said of it.
    public func delete(_ it: Deletable) async {
        guard !isBusy, let store else { return }
        isBusy = true
        defer { isBusy = false }
        if let said = await store.delete(it) { asked = said }
    }
}
