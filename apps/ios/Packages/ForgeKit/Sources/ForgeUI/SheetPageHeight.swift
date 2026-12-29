import SwiftUI

/// A pushed page reports its content and navigation bar, not the visible
/// scroll viewport. Nil restores the root page's measurement after Back.
struct SheetPageHeight: PreferenceKey {
    static let defaultValue: CGFloat? = nil
    static func reduce(value: inout CGFloat?, nextValue: () -> CGFloat?) {
        if let next = nextValue() { value = next }
    }
}
