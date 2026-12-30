import Foundation

/// Whether the app was started before, since it was installed. iOS keeps an
/// app's Keychain when the app is deleted, but not its files.
///
/// The mark is a file and not in `UserDefaults`, which are in a backup, and
/// which read as empty while iOS hasn't unlocked them yet: either would tell
/// the wrong thing about this phone.
struct FirstStart {
    /// It's in no backup, and nor is anything else in it.
    var folder: URL

    private var mark: URL { folder.appending(path: "installed", directoryHint: .notDirectory) }

    /// Throws if it can't tell.
    func isFirst() throws -> Bool {
        do {
            return try !mark.checkResourceIsReachable()
        } catch CocoaError.fileReadNoSuchFile {
            return true
        }
    }

    func isOver() throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        // Before the mark is there: one that got into a backup would come
        // back without the start that belongs to it.
        var folder = folder
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try folder.setResourceValues(values)
        try Data().write(to: mark)
    }
}
