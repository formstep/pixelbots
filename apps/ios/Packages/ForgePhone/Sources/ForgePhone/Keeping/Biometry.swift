import LocalAuthentication

/// Whether Face ID or Touch ID is set up on this phone.
enum Biometry {
    static func isSetUp() throws -> Bool {
        var why: NSError?
        let can = LAContext().canEvaluatePolicy(
            .deviceOwnerAuthenticationWithBiometrics, error: &why)
        return try isSetUp(can: can, why)
    }

    /// Only an answer that means "there's none" pairs a phone without a key
    /// for answers. Any other stops the pairing.
    static func isSetUp(can: Bool, _ why: NSError?) throws -> Bool {
        if can { return true }
        guard let why else { throw LAError(.invalidContext) }
        guard why.domain == LAErrorDomain else { throw why }
        switch LAError.Code(rawValue: why.code) {
        // Too many wrong faces: it's set up, and works again after the
        // passcode.
        case .biometryLockout: return true
        case .biometryNotEnrolled, .biometryNotAvailable, .passcodeNotSet: return false
        default: throw why
        }
    }
}
