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

extension View {
    /// The tabs are the dock's, on every screen.
    func hidesSystemTabs() -> some View {
        #if os(iOS)
            toolbarVisibility(.hidden, for: .tabBar)
        #else
            self
        #endif
    }
}
