/// An open connection to the Mac that carries lines of text both ways. The
/// relay's is ForgePhone's; a test has its own.
public protocol Lines: Sendable {
    /// Throws `LineIsTooLong` for one that can't be sent, after which the
    /// connection goes on. After any other error it doesn't.
    func send(_ line: String) async throws
    /// The Mac's next line, for one reader. Throws why once none can come.
    func next() async throws -> String
    /// Ends it: whoever waits for a line hears so.
    func close() async
}

/// A line that's longer than the connection takes. Nothing of it was sent.
public struct LineIsTooLong: Error {
    public init() {}
}
