import CryptoKit
import Foundation

@testable import ForgePhone

/// A key in memory where a phone has the Secure Enclave. It's made for one
/// test and written nowhere.
final class SoftwareSigner: PhoneSigner {
    private let key = P256.Signing.PrivateKey()

    func publicKey() -> Data { key.publicKey.derRepresentation }

    func sign(message: Data) throws -> Data {
        try key.signature(for: message).derRepresentation
    }
}
