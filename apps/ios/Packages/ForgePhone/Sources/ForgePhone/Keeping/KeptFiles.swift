import Foundation

/// What the app keeps of a Mac outside the Keychain, in a folder for each
/// pairing, by its place (docs/spec-ios.md §9.2, §9.4).
struct KeptFiles {
    /// The app's own, which is in no backup (`FirstStart`).
    let folder: URL

    /// Made if it isn't there. Where that fails, whoever writes in it finds
    /// out and says so.
    func folder(at place: Data) -> URL {
        let its = folder.appending(path: place.hex, directoryHint: .isDirectory)
        try? FileManager.default.createDirectory(at: its, withIntermediateDirectories: true)
        return its
    }

    /// Deletes what's kept of every pairing but one. Nothing else in the
    /// app's folder is touched.
    func delete(but place: Data?) throws {
        let files = FileManager.default
        guard files.fileExists(atPath: folder.path) else { return }
        for name in try files.contentsOfDirectory(atPath: folder.path)
        where name != place?.hex && name.wholeMatch(of: /[0-9a-f]{32}/) != nil {
            try files.removeItem(at: folder.appending(path: name))
        }
    }
}
