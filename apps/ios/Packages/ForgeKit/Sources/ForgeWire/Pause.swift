import Foundation

/// For `factory.work_state`, which asks only, and for `factory.pause` and
/// `factory.resume`, which change something and so carry a `request_id`.
public struct WorkParams: Codable, Hashable, Sendable {
    public var factory: String
    public var requestId: String?

    public init(factory: String, requestId: UUID? = nil) {
        (self.factory, self.requestId) = (factory, requestId?.onTheWire)
    }
}

/// Whether bots may start working in a factory.
public struct WorkState: Decodable, Hashable, Sendable {
    /// Since when nothing starts. None: work may start.
    public var pausedAtMs: Int?
}
