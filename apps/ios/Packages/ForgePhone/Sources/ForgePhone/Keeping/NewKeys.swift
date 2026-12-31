import Foundation

/// The keys made for one try at pairing. They're `Pairings`' to keep or to
/// delete.
public struct NewKeys: Sendable {
    let place: Data
    let made: MadeKey
    let madeForAnswers: MadeKey?
    /// The faces that key was made for.
    var faces: Data?

    /// Signs the connections.
    public var connection: any PhoneSigner { made.signer }
    /// The public half of the key that will sign answers. A phone without
    /// Face ID or Touch ID has none.
    public var answerKey: Data? { madeForAnswers?.signer.publicKey() }

    var names: [KeyName] { [made.name] + (madeForAnswers.map { [$0.name] } ?? []) }
}
