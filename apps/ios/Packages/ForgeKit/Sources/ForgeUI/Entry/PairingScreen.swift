import ForgeStore
import SwiftUI

/// From Pair to the Mac's yes: connecting, then the six digits. The app has
/// no yes of its own (docs/spec-ios.md §5.1).
struct PairingScreen: View {
    let pairing: Entry.Pairing
    let isLeaving: Bool
    let cancel: () -> Void

    @AccessibilityFocusState private var isAsking: Bool

    var body: some View {
        Alone {
            Group {
                switch pairing {
                case .connecting:
                    AloneTitle("Connecting to your Mac")
                    ProgressView()
                        .accessibilityHidden(true)
                        .padding(.top, Space.xl)
                case .digits(let digits):
                    AloneTitle("Is this the number on your Mac?")
                        .accessibilityFocused($isAsking)
                    Digits(digits: digits)
                    AloneWords(
                        "Your terminal shows a number too. If they're the same, press `y` there. If not, press `n` and pair again."
                    )
                    HStack(spacing: Space.m) {
                        ProgressView().accessibilityHidden(true)
                        Text("Waiting for your Mac")
                            .type(.body)
                            .foregroundStyle(Paint.text)
                    }
                    .padding(.top, Space.xl)
                }
            }
            .transition(.opacity)
        } foot: {
            WideButton("Cancel", .plain, act: cancel).disabled(isLeaving)
        }
        .animation(Motion.fade, value: pairing)
        .onChange(of: pairing, initial: true) { _, pairing in say(pairing) }
    }

    private func say(_ pairing: Entry.Pairing) {
        switch pairing {
        case .connecting: AccessibilityNotification.Announcement("Connecting to your Mac").post()
        case .digits: isAsking = true
        }
    }
}

/// In two groups of three, as the terminal has them.
struct Digits: View {
    let digits: String

    @Environment(\.measures) private var measures

    var body: some View {
        Text(verbatim: "\(digits.prefix(3)) \(digits.dropFirst(3))")
            .font(measures.mono(.largeTitle))
            .type(.largeTitle)
            .tracking(measures.largeTitle.size * Fixed.digitRoom)
            .foregroundStyle(Paint.text)
            .padding(.vertical, Space.l)
            .accessibilityLabel(Text(verbatim: Self.spoken(digits)))
    }

    /// `4 8 2, 9 1 3`
    static func spoken(_ digits: String) -> String {
        [digits.prefix(3), digits.dropFirst(3)]
            .map { $0.map(String.init).joined(separator: " ") }
            .joined(separator: ", ")
    }
}
