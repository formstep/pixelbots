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
                return .failure(Unmade("Your code's folder needs a letter in its name: Pixelbots calls it by that."))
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
