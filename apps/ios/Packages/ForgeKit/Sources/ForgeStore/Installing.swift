import ForgeLink
import ForgeWire
import Foundation
import Observation

/// Installs a template: forged reads it, you see all it would write, and only
/// that is installed.
@MainActor @Observable
public final class Installing: Identifiable {
    public enum Stage: Hashable, Sendable {
        case asks
        case reading
        case shown(Template)
        case installing(Template)
        case installed(InstalledTemplate)
    }

    public private(set) var stage = Stage.asks
    /// Why the last thing you asked for wasn't done.
    public private(set) var problem: String?
    public var address: String
    public var folder = ""
    public var version = ""
    @ObservationIgnored private let link: any DeskLink
    @ObservationIgnored private let factory: String
    @ObservationIgnored private let done: () -> Void
    @ObservationIgnored private var work: Task<Void, Never>?

    init(_ link: any DeskLink, factory: String, address: String = "", done: @escaping () -> Void = {}) {
        (self.link, self.factory, self.address, self.done) = (link, factory, address, done)
    }

    public var canLook: Bool { stage == .asks && !address.allSatisfy(\.isWhitespace) }

    /// Reads it. Nothing is written.
    public func look() {
        guard canLook else { return }
        let version = version.trimmed
        let asked = LookParams(
            factory: factory, url: address.trimmed, folder: folder.trimmed, at: version.isEmpty ? nil : version)
        (stage, problem) = (.reading, nil)
        work = Task {
            do { stage = .shown(try await link.call(.templatePreview, asked)) } catch {
                (stage, problem) = (.asks, Self.words(error))
            }
        }
    }

    /// Lets a bot of it do less. forged says whether it's less, and reads
    /// the very commit you're looking at again. Gives why it isn't taken;
    /// what you saw then stays.
    public func narrow(_ bot: String, to rules: String) async -> String? {
        guard case .shown(let seen) = stage else { return "It changed meanwhile." }
        var narrowed = seen.narrowed
        narrowed[bot] = rules
        let asked = LookParams(
            factory: factory, url: seen.url, folder: seen.folder, at: seen.commit, narrowed: narrowed)
        do {
            let now: Template = try await link.call(.templatePreview, asked)
            guard stage == .shown(seen) else { return "It changed meanwhile." }
            let new = now.refused.filter { !seen.refused.contains($0) }
            guard new.isEmpty else { return new.joined(separator: "\n") }
            stage = .shown(now)
            return nil
        } catch {
            return Self.words(error)
        }
    }

    /// Installs what's shown, if it can be.
    public func install() {
        guard case .shown(let seen) = stage, seen.refused.isEmpty else { return }
        (stage, problem) = (.installing(seen), nil)
        work = Task {
            do {
                stage = .installed(try await link.call(.templateInstall, InstallParams(factory: factory, seen)))
                done()
            } catch {
                (stage, problem) = (.shown(seen), Self.words(error))
            }
        }
    }

    /// Back to the address, to look at another.
    public func back() {
        guard case .shown = stage else { return }
        (stage, problem) = (.asks, nil)
    }

    private static func words(_ error: any Error) -> String {
        FactoryStore.words(for: error) ?? FactoryStore.notReached
    }

    func settled() async { await work?.value }
}

extension FactoryStore {
    /// None where the forged isn't beside the app: a paired phone or Mac
    /// installs nothing.
    public func installing(_ address: String = "") -> Installing? {
        (link as? any DeskLink).map { link in
            Installing(link, factory: id, address: address) { [weak self] in self?.retry([.bots, .routines]) }
        }
    }
}

extension String {
    fileprivate var trimmed: String { trimmingCharacters(in: .whitespacesAndNewlines) }
}
