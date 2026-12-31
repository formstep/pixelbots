import SwiftUI

// What only iOS has. The package's tests run on a Mac, where none of this
// is compiled: the app's build is its check.

let isPhone: Bool = {
    #if os(iOS)
        true
    #else
        false
    #endif
}()

/// Puts words where the person can paste them. Only ever at their own tap on
/// "Copy".
@MainActor
func copy(_ words: String) {
    #if os(iOS)
        UIPasteboard.general.string = words
    #endif
}

/// The app's own page in iOS's Settings.
@MainActor
var settingsPage: URL? {
    #if os(iOS)
        URL(string: UIApplication.openSettingsURLString)
    #else
        nil
    #endif
}

extension View {
    /// The phone doesn't lock by itself while it `isOn`.
    func keepsAwake(_ isOn: Bool) -> some View {
        #if os(iOS)
            onChange(of: isOn, initial: true) { _, isOn in
                UIApplication.shared.isIdleTimerDisabled = isOn
            }
        #else
            self
        #endif
    }

    /// For what isn't written in a language.
    func takesACode() -> some View {
        #if os(iOS)
            textInputAutocapitalization(.never)
                .keyboardType(.asciiCapable)
                .autocorrectionDisabled()
                .submitLabel(.done)
        #else
            autocorrectionDisabled()
        #endif
    }

    /// A screen over the whole of this one. A Mac, where only tests run, has
    /// none and shows a sheet.
    func covers(
        isPresented: Binding<Bool>, onDismiss: @escaping () -> Void,
        @ViewBuilder content: @escaping () -> some View
    ) -> some View {
        #if os(iOS)
            fullScreenCover(isPresented: isPresented, onDismiss: onDismiss, content: content)
        #else
            sheet(isPresented: isPresented, onDismiss: onDismiss, content: content)
        #endif
    }

    /// What's lifted by a long press, with its corners.
    func lifts(as shape: some Shape) -> some View {
        #if os(iOS)
            contentShape(.contextMenuPreview, shape)
        #else
            self
        #endif
    }

    /// The tabs are the dock's, on every screen.
    func hidesSystemTabs() -> some View {
        #if os(iOS)
            toolbarVisibility(.hidden, for: .tabBar)
        #else
            self
        #endif
    }
}
