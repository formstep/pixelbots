/// Counts what was sent to change something and has no answer yet: leaving
/// the app waits for that (docs/spec-ios.md §10.4).
@MainActor
final class Writes {
    private var count = 0
    /// Called once none is under way any more.
    var onceDone: (() -> Void)?

    var areUnderWay: Bool { count > 0 }

    func during<Value>(_ write: () async throws -> Value) async rethrows -> Value {
        count += 1
        defer {
            count -= 1
            if count == 0 { onceDone?() }
        }
        return try await write()
    }
}
