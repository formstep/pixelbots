import CryptoKit
import ForgeLink
import ForgeWire
import Foundation

/// A key in memory in place of the Secure Enclave's, for the made-up factory.
/// What it signs isn't what `forge-phone` builds for a Mac: only `DemoLink`
/// checks it.
struct DemoKey: AnswerKey {
    private let key = P256.Signing.PrivateKey()

    func sign(_ answer: ToSign) async throws(SigningEnd) -> Data {
        guard let signature = try? key.signature(for: Self.message(answer)) else { throw .gone }
        return signature.derRepresentation
    }

    func signed(_ signature: String, for answer: ToSign) -> Bool {
        guard let der = Data(base64Encoded: signature),
            let its = try? P256.Signing.ECDSASignature(derRepresentation: der)
        else { return false }
        return key.publicKey.isValidSignature(its, for: Self.message(answer))
    }

    private static func message(_ its: ToSign) -> Data {
        let parts = [
            its.factory, "\(its.ask)", its.answer.rawValue, its.shown, its.requestId.uuidString,
        ]
        return Data(parts.joined(separator: "\0").utf8)
    }
}
