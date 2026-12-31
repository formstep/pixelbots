import ForgeLink
import ForgeText
import ForgeWire
import Foundation
import Observation

/// Makes a factory: which code its bots work on, and where the factory goes.
/// Nothing is written before you say so, and whether a folder will do is
/// forged's to say.
@MainActor @Observable
public final class NewFactory {
    /// Your code's folder. None works too: its bots then work without files.
    public var code: URL? {
        didSet {
            problem = nil
            if place == suggested { place = suggest() }
        }
    }
    /// The folder the factory goes in.
    public var place: URL { didSet { problem = nil } }
    public private(set) var isMaking = false
    public private(set) var problem: String?
    /// It follows your code's name until you choose another.
    @ObservationIgnored private var suggested: URL
    @ObservationIgnored private let home: URL

    public init(home: URL = .homeDirectory) {
        self.home = home
        suggested = home.appending(path: "factories/my-factory")
        place = suggested
    }

    private func suggest() -> URL {
        suggested = home.appending(path: "factories/\(code?.lastPathComponent.asId ?? "my-factory")")
        return suggested
    }

    /// `~/factories/shop`
    public static func written(_ folder: URL, home: URL = .homeDirectory) -> String {
        let (path, home) = (folder.path(percentEncoded: false), home.path(percentEncoded: false))
        let its = path.count > 1 && path.hasSuffix("/") ? String(path.dropLast()) : path
        let top = home.hasSuffix("/") ? home : home + "/"
        return its.hasPrefix(top) ? "~/" + its.dropFirst(top.count) : its
    }

    /// What forged is asked for, or why it isn't.
    func params() -> Result<NewFactoryParams, Unmade> {
        guard let id = place.lastPathComponent.asId else {
            return .failure(Unmade("The factory is named after its folder, and that name needs a letter."))
        }
        // What its files let bots do comes with a factory that's there, so
        // it's never taken for a new one.
        if FileManager.default.fileExists(atPath: place.appending(path: "forge.toml").path) {
            return .failure(
                Unmade("There's a factory in \(Self.written(place, home: home)) already. Choose another folder."))
        }
        var folder: NewFolder?
        if let code {
            guard let name = code.lastPathComponent.asId else {
                return .failure(Unmade("Your code's folder needs a letter in its name: Forge calls it by that."))
            }
            folder = NewFolder(name: name, path: code.resolvingSymlinksInPath().path(percentEncoded: false).withoutLastSlash)
        }
        return .success(
            NewFactoryParams(
                path: place.path(percentEncoded: false).withoutLastSlash, id: id, name: id, folder: folder))
    }

    struct Unmade: Error, Hashable {
        let why: String
        init(_ why: String) { self.why = why }
    }

    /// Whether it was made.
    @discardableResult
    public func make(in session: Session) async -> Bool {
        guard !isMaking else { return false }
        switch params() {
        case .failure(let unmade): problem = unmade.why
        case .success(let params):
            isMaking = true
            problem = await session.make(params)
            isMaking = false
        }
        return problem == nil
    }
}

extension String {
    fileprivate var withoutLastSlash: String { count > 1 && hasSuffix("/") ? String(dropLast()) : self }
}

/// The first bots beside the lead: Forge asks whether it may look at your
/// project, and what they should help with, and you tick the ones you want.
@MainActor @Observable
public final class FirstBots: Identifiable {
    public struct Pick: Hashable, Sendable, Identifiable {
        public fileprivate(set) var bot: SuggestedBot
        public var isTicked: Bool
        /// Its `bot.toml`, once you let it do less.
        public fileprivate(set) var narrowed: String?
        public var rules: String { narrowed ?? bot.botToml }
        public var id: String { bot.id }
    }
    public enum Stage: Hashable, Sendable {
        case opening
        /// May Forge look through this folder?
        case asks(folder: String)
        case reading
        /// What should they help with? With what Forge found, or why it
        /// found nothing.
        case helps(found: String?, unread: String?)
        case suggesting
        case picks
        case adding
        case added([String])
        case failed(String)
    }

    public private(set) var stage = Stage.opening
    public var answer = ""
    public var picks: [Pick] = []
    public private(set) var problem: String?
    @ObservationIgnored private let link: any DeskLink
    @ObservationIgnored private let factory: String
    /// The bots there are, which aren't suggested.
    @ObservationIgnored private let here: Set<String>
    @ObservationIgnored private var mayRead = false
    @ObservationIgnored private var work: Task<Void, Never>?

    init(_ link: any DeskLink, factory: String, here: Set<String>) {
        (self.link, self.factory, self.here) = (link, factory, here)
    }

    /// Asks forged which folder it would read. Nothing in it is read yet.
    public func begin() {
        guard stage == .opening, work == nil else { return }
        go { [self] in
            let found = try await suggest()
            stage = found.folder.map { .asks(folder: $0) } ?? .helps(found: nil, unread: found.unread)
        }
    }

    public func mayRead(_ may: Bool) {
        guard case .asks = stage else { return }
        mayRead = may
        guard may else { return stage = .helps(found: nil, unread: nil) }
        stage = .reading
        go { [self] in
            let found = try await suggest()
            stage = .helps(found: found.found, unread: found.unread)
        }
    }

    public func suggestBots() {
        guard case .helps = stage else { return }
        stage = .suggesting
        go { [self] in
            picks = try await suggest().bots.filter { !here.contains($0.id) }
                .map { Pick(bot: $0, isTicked: $0.ticked) }
            stage = .picks
        }
    }

    public func add() {
        let ticked = picks.filter(\.isTicked).map(\.id)
        let narrowed = narrowed.filter { ticked.contains($0.key) }
        guard stage == .picks, !ticked.isEmpty else { return }
        (stage, problem) = (.adding, nil)
        work = Task {
            do {
                let added: AddedBots = try await link.call(
                    .starterAdd, AddBotsParams(factory: factory, bots: ticked, narrowed: narrowed))
                stage = .added(added.bots)
            } catch {
                problem = FactoryStore.words(for: error) ?? FactoryStore.notReached
                stage = .picks
            }
        }
    }

    /// Lets a bot do less before it's added. forged says whether it's less.
    /// Gives why it isn't taken.
    public func narrow(_ bot: String, to rules: String) async -> String? {
        guard stage == .picks else { return "It changed meanwhile." }
        var narrowed = narrowed
        narrowed[bot] = rules
        do {
            let now = try await suggest(narrowed).bots.first { $0.id == bot }
            guard let now, let at = picks.firstIndex(where: { $0.id == bot }) else {
                return "It changed meanwhile."
            }
            if let why = now.refused, !why.isEmpty { return why.joined(separator: "\n") }
            (picks[at].bot, picks[at].narrowed) = (now, rules == now.botToml ? nil : rules)
            return nil
        } catch {
            return FactoryStore.words(for: error) ?? FactoryStore.notReached
        }
    }

    private var narrowed: [String: String] {
        picks.reduce(into: [:]) { $0[$1.id] = $1.narrowed }
    }

    private func suggest(_ narrowed: [String: String] = [:]) async throws -> Suggestions {
        try await link.call(
            .starterSuggest, SuggestParams(factory: factory, read: mayRead, answer: answer, narrowed: narrowed))
    }

    private func go(_ next: @escaping () async throws -> Void) {
        work = Task {
            do { try await next() } catch {
                stage = .failed(FactoryStore.words(for: error) ?? FactoryStore.notReached)
            }
        }
    }

    func settled() async { await work?.value }
}

extension FactoryStore {
    /// None where the forged isn't beside the app.
    public func firstBots() -> FirstBots? {
        let here = Set((bots.value ?? []).map(\.id))
        return (link as? any DeskLink).map { FirstBots($0, factory: id, here: here) }
    }

    /// Whether the lead is its only bot and nothing was said to it yet.
    public var isNew: Bool {
        guard isHere, let bots = bots.value, bots.count == 1, bots.first?.id == lead?.id else { return false }
        let chat = chat(.lead)
        return chat.isRead && !chat.messages.contains { $0.authorKind != .known(.forge) }
    }
}
