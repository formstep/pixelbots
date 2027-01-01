import SwiftUI

/// Used in chat and full results. Compact Done previews omit the warning.
struct PhoneResultWarning: View {
    static let words = "Written after reading something from outside. Check it before you rely on it."

    var body: some View { WarningLine(words: Self.words) }
}
