import ForgeWire

/// How long the app waits for the Mac, and how much it asks at once
/// (docs/spec-ios.md §10.1).
public struct Patience: Sendable {
    public var handshake: Duration = .seconds(10)
    public var hello: Duration = .seconds(10)
    /// Somebody has to compare digits on the Mac, which has 120 seconds.
    public var pairing: Duration = .seconds(130)
    /// A service has 60 seconds to start.
    public var start: Duration = .seconds(70)
    /// You have ten minutes to sign in to one.
    public var signIn: Duration = .seconds(610)
    public var read: Duration = .seconds(15)
    public var write: Duration = .seconds(30)
    /// Between two questions whether the Mac is still there.
    public var ping: Duration = .seconds(20)
    public var pong: Duration = .seconds(10)
    /// Before each next try to connect; the last one from then on.
    public var waits: [Duration] = [1, 2, 4, 8, 16, 30].map { .seconds($0) }
    /// Before the next try once too much was sent.
    public var tooMany: Duration = .seconds(60)
    /// How long a connection lasts until the waits start over.
    public var steady: Duration = .seconds(60)
    /// Calls without an answer; more wait their turn. forged reads no
    /// further past 16.
    public var atOnce = 12

    public init() {}

    func answer(to method: Method) -> Duration {
        method.isWrite ? write : read
    }
}
