import ForgeLink
import ForgeStore
import ForgeText
import SwiftUI

/// What went wrong, over the buttons of the screen it began from. It's read
/// when it comes.
struct EntryFailure: View {
    /// None while nothing did. A command is between backticks.
    let words: String?
    /// Whether iOS's Settings put it right.
    var opensSettings = false

    /// How a pairing ended.
    init(_ end: PairingEnd?) {
        // forged's words and a relay's address may be anything.
        words = (end?.words).map { flowing($0) }
        opensSettings = end == .faceIDOff
    }

    init(words: String?) { self.words = words }

    var body: some View {
        VStack(spacing: Space.s) {
            if let words {
                FailureLine(words: words, isCoded: true)
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(Text(verbatim: words.spoken))
            }
            if opensSettings { SettingsButton() }
        }
        .onChange(of: words, initial: true) { _, words in
            if let words { AccessibilityNotification.Announcement(words.spoken).post() }
        }
    }
}
