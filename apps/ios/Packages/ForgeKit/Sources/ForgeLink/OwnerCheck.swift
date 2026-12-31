/// Asks whether it's the phone's owner who holds it, for the app lock
/// (docs/spec-ios.md §5.15). The real one is ForgePhone's.
public protocol OwnerCheck: Sendable {
    /// Whether the phone can tell: it has a passcode.
    func canTell() -> Bool
    /// Asks for Face ID, or for the passcode where that doesn't work. False
    /// for whatever isn't a yes. Cancelling the task takes the question away.
    func isOwner() async -> Bool
}
