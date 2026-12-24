import SwiftUI

// What only iOS has. The package's tests run on a Mac, where none of this
// is compiled: the app's build is its check.

extension View {
    /// A pushed screen has a back button and no tabs.
    func hidesTabs() -> some View {
        #if os(iOS)
            toolbarVisibility(.hidden, for: .tabBar)
        #else
            self
        #endif
    }
}
