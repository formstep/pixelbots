import SwiftUI

/// A pushed editor needs the sheet's large detent, not the height of its
/// short Settings parent. The sheet owns its one presentation preference.
struct ExpandedSheet: PreferenceKey {
    static let defaultValue = false
    static func reduce(value: inout Bool, nextValue: () -> Bool) {
        value = value || nextValue()
    }
}
