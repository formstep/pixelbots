import ForgeWire
import Foundation

/// How a link brings your answers to a Mac from another device
/// (docs/spec-relay.md §6).
public enum AnswerMeans: Sendable {
    /// It brings none: they're drawn, and can't be given.
    case none
    /// A mention's, which lets a bot do nothing, and no other: those come
    /// with milestone I9 (docs/spec-ios.md §14).
    case mentions
    /// Those that need no signature. This device has no key for the others.
    case unsigned
    /// Those that need no signature, as the key is gone: a face or a finger
    /// was added or removed since the device was paired.
    case keyGone
    case signed(by: any AnswerKey)
}

/// The key that signs an answer, each time after Face ID or Touch ID.
public protocol AnswerKey: Sendable {
    /// The signature, in DER.
    func sign(_ answer: ToSign) async throws(SigningEnd) -> Data
}

/// What an answer's signature is made for. The Mac's own key goes with it,
/// which the `AnswerKey` knows.
public struct ToSign: Hashable, Sendable {
    public let factory: String
    public let ask: Int
    public let answer: AnswerParams.Answer
    /// Of the ask as it stands on the screen.
    public let shown: String
    public let requestId: UUID

    public init(
        factory: String, ask: Int, answer: AnswerParams.Answer, shown: String, requestId: UUID
    ) {
        (self.factory, self.ask, self.answer) = (factory, ask, answer)
        (self.shown, self.requestId) = (shown, requestId)
    }
}

/// Why there's no signature. Nothing is sent then.
public enum SigningEnd: Error, Hashable, Sendable {
    /// Face ID was cancelled, or didn't know you.
    case cancelled
    /// The key is gone: a face or a finger was added or removed since the
    /// device was paired.
    case gone
    /// iOS didn't let it sign, for another reason. It may the next time.
    case failed
}
