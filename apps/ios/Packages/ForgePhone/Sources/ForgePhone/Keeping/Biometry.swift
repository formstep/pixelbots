import LocalAuthentication

/// Whether Face ID or Touch ID is set up on this phone.
enum Biometry {
    static func isSetUp() throws -> Bool {
        let context = LAContext()
        var why: NSError?
        let can = context.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: &why)
        // The context knows its kind only once it was asked.
        return try isSetUp(can: can, why, kind: context.biometryType)
    }

    /// What stands for the faces or fingers that are set up. It's another once
    /// one is added or removed, and may be with a new version of iOS.
    static func faces() -> Data? {
        let context = LAContext()
        _ = context.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: nil)
        return context.domainState.biometry.stateHash
    }

    /// Only an answer that means "there's none" pairs a phone without a key
    /// for answers. Any other stops the pairing.
    static func isSetUp(can: Bool, _ why: NSError?, kind: LABiometryType) throws -> Bool {
        if can { return true }
        guard let why else { throw LAError(.invalidContext) }
        guard why.domain == LAErrorDomain else { throw why }
        switch LAError.Code(rawValue: why.code) {
        // Too many wrong faces: it's set up, and works again after the
        // passcode.
        case .biometryLockout: return true
        case .biometryNotEnrolled, .passcodeNotSet: return false
        // Also said where Face ID is turned off for this app in Settings. Only
        // a phone that has neither kind has none.
        case .biometryNotAvailable where kind == .none: return false
        default: throw why
        }
    }
}
