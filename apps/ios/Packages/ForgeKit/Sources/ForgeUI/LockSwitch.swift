import ForgeStore
import ForgeText
import SwiftUI

/// Whether the app asks who you are when it's opened (docs/spec-ios.md
/// §5.15).
struct LockSwitch: View {
    @Bindable var lock: AppLock

    var body: some View {
        Toggle(isOn: $lock.isOn) {
            Row(hasLead: false) {
            } main: {
                RowText(
                    title: Text("Face ID to open Forge"),
                    second: lock.canLock
                        ? nil : SecondLine(.words("Set a passcode on this phone to use this.")))
            } tail: {
            }
        }
        .toggleStyle(.switch)
        .tint(Paint.accentFill)
        .disabled(!lock.canLock)
    }
}

extension EnvironmentValues {
    /// None on the made-up factory and in the Mac app.
    @Entry var appLock: AppLock?
}
