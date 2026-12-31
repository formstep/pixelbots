import CryptoKit
import Foundation

/// What the app keeps of a Mac outside the Keychain, in a folder for each
/// pairing (docs/spec-ios.md §9.2, §9.4). It's named by the pairing's own key
/// for connections and not by the Mac's place: a Mac you pair with again has
/// the same place, but knows the phone by another number, and would do what
/// waited from before a second time.
struct KeptFiles {
    /// The app's own, which is in no backup (`FirstStart`).
    let folder: URL

    /// Made if it isn't there. Where that fails, whoever writes in it finds
    /// out and says so.
    func folder(of pairing: Pairing) -> URL {
        let its = folder.appending(path: Self.name(of: pairing), directoryHint: .isDirectory)
        try? FileManager.default.createDirectory(at: its, withIntermediateDirectories: true)
        return its
    }

    /// Deletes what's kept of every pairing but one. Nothing else in the
    /// app's folder is touched.
    func delete(but pairing: Pairing?) throws {
        let kept = pairing.map(Self.name(of:))
        let files = FileManager.default
        guard files.fileExists(atPath: folder.path) else { return }
        for name in try files.contentsOfDirectory(atPath: folder.path)
        where name != kept && name.wholeMatch(of: /[0-9a-f]{64}|[0-9a-f]{32}/) != nil {
            try files.removeItem(at: folder.appending(path: name))
        }
    }

    /// Hashed, as a label is as long as its vault makes it.
    private static func name(of pairing: Pairing) -> String {
        Data(SHA256.hash(data: pairing.connectionKey.label)).hex
    }
}
