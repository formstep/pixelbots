import ForgeLink
import LocalAuthentication

/// Whether it's the phone's owner, by Face ID or the passcode. It opens no
/// key: a signed answer asks for a face of its own each time.
public struct PhoneOwner: OwnerCheck {
    public init() {}

    public func canTell() -> Bool {
        var why: NSError?
        let can = LAContext().canEvaluatePolicy(.deviceOwnerAuthentication, error: &why)
        return Self.canTell(can: can, why)
    }

    /// Only a phone that says it has no passcode opens without one. Whatever
    /// else is wrong, it stays locked.
    static func canTell(can: Bool, _ why: NSError?) -> Bool {
        can || why?.domain != LAErrorDomain || why?.code != LAError.Code.passcodeNotSet.rawValue
    }

    public func isOwner() async -> Bool {
        // It's this call's alone, and ending it from another thread is what
        // `invalidate` is for.
        nonisolated(unsafe) let context = LAContext()
        return await withTaskCancellationHandler {
            let said = try? await context.evaluatePolicy(
                .deviceOwnerAuthentication, localizedReason: "Open Pixelbots")
            return said == true
        } onCancel: {
            context.invalidate()
        }
    }
}
