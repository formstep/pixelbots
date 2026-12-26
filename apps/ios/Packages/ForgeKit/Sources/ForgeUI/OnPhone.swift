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

extension View {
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
