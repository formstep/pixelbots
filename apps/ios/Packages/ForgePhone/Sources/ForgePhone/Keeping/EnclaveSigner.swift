#if os(iOS)
    import CryptoKit
    import Foundation
    import Security

    /// A key that the Secure Enclave made and never gives away. It signs only
    /// while the phone is unlocked; one for answers asks for Face ID or Touch
    /// ID each time.
    final class EnclaveSigner: PhoneSigner {
        /// It's never changed, and iOS lets any thread sign with it; only its
        /// type doesn't say so. Not private, so that a test can ask it how it's
        /// protected.
        nonisolated(unsafe) let key: SecKey
        private let der: Data

        init(_ key: SecKey) throws {
            var why: Unmanaged<CFError>?
            guard let publicKey = SecKeyCopyPublicKey(key) else { throw KeepError.noKey }
            guard let point = SecKeyCopyExternalRepresentation(publicKey, &why) else {
                throw KeepError(why)
            }
            self.key = key
            der = try P256.Signing.PublicKey(x963Representation: point as Data).derRepresentation
        }

        func publicKey() -> Data { der }

        func sign(message: Data) throws -> Data {
            var why: Unmanaged<CFError>?
            guard
                let signature = SecKeyCreateSignature(
                    key, .ecdsaSignatureMessageX962SHA256, message as CFData, &why)
            else { throw KeepError(why) }
            return signature as Data
        }
    }

    extension KeepError {
        init(_ why: Unmanaged<CFError>?) {
            guard let why else {
                self = .refused(0)
                return
            }
            self.init(refusal: why.takeRetainedValue() as Error as NSError)
        }
    }
#endif
