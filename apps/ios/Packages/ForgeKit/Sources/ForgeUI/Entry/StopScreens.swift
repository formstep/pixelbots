import ForgeLink
import ForgeStore
import ForgeText
import SwiftUI

/// Covers a paired phone's screens while its Mac doesn't let it in, isn't
/// its Mac, or doesn't fit with this app (docs/spec-ios.md §4.7, §5.16).
struct StopScreen: View {
    let entry: Entry
    let paired: Entry.Paired
    let stop: Stop
    let paste: () -> Void

    @State private var asks = false

    var body: some View {
        switch stop.kind {
        case .notLetIn:
            Alone {
                AloneSymbol(.locked)
                AloneTitle("This phone isn't let in")
                AloneWords(
                    "It was probably removed on \(inALine(paired.mac)). If you didn't remove it, try again first."
                )
            } foot: {
                buttons
            }
        case .wrongMac:
            Alone {
                AloneSymbol(.onMac)
                AloneTitle("This isn't your Mac")
                AloneWords(
                    "The Mac that answered isn't the one this phone was paired with, and nothing was sent to it. If you removed every phone on your Mac and paired one again, pair this phone again."
                )
            } foot: {
                buttons
            }
        case .update(let side, let words):
            UpdateScreen(side: side, words: words) {
                EntryFailure(words: reach)
                again
            }
        }
    }

    @ViewBuilder private var buttons: some View {
        if let end = entry.ended {
            EntryFailure(end)
        } else {
            EntryFailure(words: entry.couldntForget ? Self.couldntForget : reach)
        }
        again
        WideButton("Pair again", .plain, act: paste)
        WideButton("Forget this Mac", .destructive) { asks = true }
            .confirmationDialog(
                Text(verbatim: "Forget \(inALine(paired.mac))?"), isPresented: $asks,
                titleVisibility: .visible
            ) {
                Button("Forget", role: .destructive, action: forget)
                Button("Cancel", role: .cancel) {}
            } message: {
                Text(verbatim: Self.forgets(paired.number))
            }
    }

    private var again: some View {
        WideButton("Try again", act: entry.tryAgain).disabled(stop.isTrying)
    }

    private static let couldntForget =
        "This phone couldn't delete its keys. Try again, and restart the phone if that doesn't help."

    static func forgets(_ number: Int) -> String {
        "This phone's keys for it are deleted. If your Mac still lists this phone, run forge phone remove \(number) there."
    }

    /// Why the last try didn't even reach the Mac.
    private var reach: String? {
        stop.reach.map {
            [$0.head + ".", $0.words(in: entry.clock.calendar)].filter { !$0.isEmpty }
                .joined(separator: " ")
        }
    }

    private func forget() { Task { await entry.forget() } }
}

/// The app and the Mac's Forge don't fit together. forged's sentence says
/// more.
struct UpdateScreen<Foot: View>: View {
    let side: Why.Side
    let words: String
    @ViewBuilder let foot: Foot

    var body: some View {
        Alone {
            SystemSymbol.update.image
                .font(.system(size: Fixed.aloneSystemSymbol))
                .frame(height: Fixed.aloneSymbol)
                .foregroundStyle(Paint.muted)
                .accessibilityHidden(true)
            AloneTitle(side == .app ? "Update Forge on this phone" : "Update Forge on your Mac")
            AloneWords(flowing(words))
        } foot: {
            foot
        }
    }
}
