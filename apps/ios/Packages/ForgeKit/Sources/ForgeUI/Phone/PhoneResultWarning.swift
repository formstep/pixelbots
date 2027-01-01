import SwiftUI

/// This warning precedes a result wherever its words or pictures are read.
struct PhoneResultWarning: View {
    static let words = "Written after reading something from outside. Check it before you rely on it."

    var body: some View { WarningLine(words: Self.words) }
}
