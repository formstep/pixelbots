/// An open connection to the Mac that carries lines of text both ways. The
/// relay's is ForgePhone's; a test has its own.
public protocol Lines: Sendable {
    /// Throws if the connection doesn't take it.
    func send(_ line: String) async throws
    /// The Mac's next line, for one reader. Throws why once none can come.
    func next() async throws -> String
    /// Ends it: whoever waits for a line hears so.
    func close() async
}
