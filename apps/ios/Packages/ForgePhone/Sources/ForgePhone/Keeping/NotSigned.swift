import Foundation
import LocalAuthentication
import Security

/// Why the answer key didn't sign.
enum NotSigned: Error, Hashable {
    /// Face ID was cancelled, by you or by iOS.
    case cancelled
    /// It didn't know you.
    case notYou
    /// It can't be asked now, and could be later: the phone is locked, or
    /// there were too many wrong faces.
    case notNow
    /// iOS said no to the key itself, or for a reason this app doesn't know.
    case refused(KeepError)

    /// By the first error in the chain that says one of them, as iOS wraps
    /// Face ID's answer in one of the Keychain's.
    init(_ error: any Error) {
        switch error {
        case KeepError.refused(Int(errSecInteractionNotAllowed), _): self = .notNow
        case KeepError.refused(Int(errSecUserCanceled), _): self = .cancelled
        case let kept as KeepError: self = .refused(kept)
        default: self = Self.of(error)
        }
    }

    private static func of(_ error: any Error) -> NotSigned {
        known(error as NSError) ?? .refused(KeepError(refusal: error as NSError))
    }

    private static func known(_ error: NSError) -> NotSigned? {
        switch (error.domain, error.code) {
        case (LAErrorDomain, _):
            switch LAError.Code(rawValue: error.code) {
            case .userCancel, .systemCancel, .appCancel, .userFallback: return .cancelled
            case .authenticationFailed: return .notYou
            case .biometryLockout, .notInteractive: return .notNow
            default: break
            }
        case (NSOSStatusErrorDomain, Int(errSecUserCanceled)): return .cancelled
        case (NSOSStatusErrorDomain, Int(errSecInteractionNotAllowed)): return .notNow
        default: break
        }
        for under in error.underlyingErrors {
            if let known = known(under as NSError) { return known }
        }
        return nil
    }
}

extension LAContext {
    /// One for a single signature, so that an earlier yes never counts for
    /// another answer.
    static func forAnAnswer() -> LAContext {
        let context = LAContext()
        context.localizedReason = "Confirm your answer"
        // There's no other way to say yes than the one the key asks for.
        context.localizedFallbackTitle = ""
        return context
    }
}
