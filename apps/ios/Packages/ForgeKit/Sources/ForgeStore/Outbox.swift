import Foundation

/// The messages of one factory that the Mac doesn't have yet, each in a file
/// of its own (docs/spec-ios.md §9.3, §10.2). Without a folder nothing is
/// kept: the Forge on this Mac and the made-up one have none.
@MainActor
final class Outbox {
    /// A message as it's kept.
    struct Kept: Codable, Hashable {
        var id: UUID
        /// The chat it was written in, as the wire has it.
        var place: String
        var text: String
        var request: UUID
        /// When it was first sent by that request. None if it never was.
        var firstSent: Int?
        /// In forged's words.
        var refusal: String?
        /// Its place among the others.
        var order = 0
    }

    private let folder: URL?
    private var orders: [UUID: Int] = [:]

    init(in folder: URL? = nil) { self.folder = folder }

    /// The folder of a factory's in that of a Mac. Its id is the Mac's word,
    /// so nothing in it can lead out of there.
    convenience init(of factory: String, in mac: URL?) {
        self.init(
            in: mac?.appending(path: Self.name(factory), directoryHint: .isDirectory)
                .appending(path: "outbox", directoryHint: .isDirectory))
    }

    private static func name(_ factory: String) -> String {
        let plain = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyz0123456789-_")
        let name = factory.addingPercentEncoding(withAllowedCharacters: plain) ?? ""
        return name.isEmpty ? "%" : name
    }

    /// What's there, in the order it was written. One that can't be read
    /// stays as it is and keeps none of the others back.
    func read() -> [Kept] {
        guard let folder,
            let files = try? FileManager.default.contentsOfDirectory(
                at: folder, includingPropertiesForKeys: nil)
        else { return [] }
        let kept = files.compactMap { file -> Kept? in
            guard let data = try? Data(contentsOf: file),
                let one = try? JSONDecoder().decode(Kept.self, from: data),
                file.lastPathComponent == self.file(of: one.id, in: folder).lastPathComponent
            else { return nil }
            return one
        }
        for one in kept { orders[one.id] = one.order }
        return kept.sorted { ($0.order, $0.id.uuidString) < ($1.order, $1.id.uuidString) }
    }

    /// Back once it's on disk, whole. If it throws, what was there still is.
    func keep(_ message: Outgoing, of talk: Talk) throws {
        guard let folder else { return }
        // Never the Mac's own: it's gone once the Mac is forgotten, and an
        // answer that comes late mustn't bring it back.
        try Self.make(folder.deletingLastPathComponent())
        try Self.make(folder)
        let order = orders[message.id] ?? (orders.values.max() ?? 0) + 1
        orders[message.id] = order
        let kept = Kept(
            id: message.id, place: talk.source, text: message.text, request: message.request,
            firstSent: message.firstSent, refusal: message.refusal, order: order)
        try JSONEncoder().encode(kept).write(to: file(of: message.id, in: folder), options: Self.writing)
    }

    private static func make(_ folder: URL) throws {
        do {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false)
        } catch CocoaError.fileWriteFileExists {
            // From a message before.
        }
    }

    func remove(_ id: Outgoing.ID) throws {
        orders[id] = nil
        guard let folder else { return }
        let file = file(of: id, in: folder)
        do {
            try FileManager.default.removeItem(at: file)
        } catch {
            guard FileManager.default.fileExists(atPath: file.path) else { return }
            throw error
        }
    }

    /// A phone's are closed while it's locked. A Mac has no such protection.
    private static var writing: Data.WritingOptions {
        #if os(iOS)
            [.atomic, .completeFileProtection]
        #else
            .atomic
        #endif
    }

    private func file(of id: UUID, in folder: URL) -> URL {
        folder.appending(path: "\(id.uuidString.lowercased()).json", directoryHint: .notDirectory)
    }
}

extension Outgoing {
    /// As it stands after the app was ended: one that was being sent may be
    /// at the Mac.
    init(_ kept: Outbox.Kept) {
        self.init(id: kept.id, text: kept.text, state: .held)
        (request, firstSent) = (kept.request, kept.firstSent)
        state = kept.refusal.map(State.refused) ?? resting
    }

    var refusal: String? {
        if case .refused(let words) = state { words } else { nil }
    }

    /// How it stands while nothing is tried.
    var resting: State { firstSent == nil ? .held : .unconfirmed }
}
