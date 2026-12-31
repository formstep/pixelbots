import ForgeLink
import ForgeWire

/// What a list gave of the newest of something.
struct Fitted<Value: Sendable>: Sendable {
    let read: Value
    /// How many were asked for in the end: with as many there may be more.
    let limit: Int
}

/// Asks for up to `limit` of something, and for half as many as long as the
/// Mac's answer would be longer than a phone may be sent (docs/spec-ios.md
/// §4.6). Any other refusal is the Mac's last word.
func fitting<Value: Sendable>(
    _ limit: Int, _ read: @Sendable (_ limit: Int) async throws -> Value
) async throws -> Fitted<Value> {
    var limit = limit
    while true {
        do {
            return Fitted(read: try await read(limit), limit: limit)
        } catch LinkError.refused(let error) where error.isTooLong && limit > 1 {
            try Task.checkCancellation()
            limit /= 2
        }
    }
}
