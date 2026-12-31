import struct Foundation.URL

/// This phone's one pairing, as the screens know it. The real one is
/// ForgePhone's, with the keys in the Secure Enclave.
public protocol MacKeeper: Sendable {
    /// What a pasted or typed text is.
    func reading(of text: String) -> CodeReading
    /// The Mac this phone is paired with. None if it isn't paired.
    func current() async throws(KeysEnd) -> KeptMac?
    /// Pairs by a code, in place of the pairing before. `show` gets the six
    /// digits. Cancelling the task stops it; if it throws, the pairing before
    /// is as it was.
    ///
    /// Connect to `current()` at once after it: a Mac that doesn't see the
    /// phone again within 30 seconds forgets it.
    func pair(
        with text: String, show: @escaping @Sendable (String) async -> Void
    ) async throws(PairingEnd)
    /// Deletes the pairing, its keys and what's kept of the Mac. If it throws,
    /// something is still there.
    func forget() async throws
}

/// A Mac this phone is paired with, and the way to it.
public struct KeptMac: Sendable {
    public var name: String
    /// The phone's number on it.
    public var number: Int
    public var link: any Link
    /// Where what's kept of it is. Without one nothing is.
    public var folder: URL?

    public init(name: String, number: Int, link: any Link, folder: URL? = nil) {
        (self.name, self.number, self.link, self.folder) = (name, number, link, folder)
    }
}

/// Why it can't be said which Mac this phone is paired with. Neither means
/// that it isn't, and nothing was deleted.
public enum KeysEnd: Error, Hashable, Sendable {
    /// iOS didn't open the Keychain.
    case closed
    /// This app can't read the pairing that's there, or its key is gone.
    case unreadable
}

/// What a text is as a pairing code (docs/spec-ios.md §5.1).
public enum CodeReading: Hashable, Sendable {
    case code
    /// A code of another version than this app knows.
    case newer
    case none
}
