import ForgeLink
import SwiftUI

/// The app without a pairing (docs/spec-ios.md §5.1).
struct Welcome: View {
    /// How the last pairing failed.
    let ended: PairingEnd?
    let scan: () -> Void
    let paste: () -> Void

    @Environment(\.measures) private var measures

    var body: some View {
        Alone {
            AppMark()
            Text("Your bots, from your phone")
                .type(.title1)
                .foregroundStyle(Paint.text)
                .accessibilityAddTraits(.isHeader)
            AloneWords("On your Mac, open Settings in Pixelbots and press Pair. Then scan the code it shows.")
        } foot: {
            EntryFailure(ended)
            WideButton("Scan the code", .main, symbol: .scan, act: scan)
            WideButton("Paste the code", .plain, act: paste)
            HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                Symbol.locked.drawn(beside: .footnote, measures)
                    .accessibilityHidden(true)
                Text(
                    "Encrypted between this phone and your Mac. The relay that carries it can't read it."
                )
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .type(.footnote)
            .foregroundStyle(Paint.muted)
            .padding(.top, Space.m)
        }
    }
}
