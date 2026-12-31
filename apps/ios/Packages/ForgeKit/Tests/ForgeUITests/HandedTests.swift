import AppKit
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeText
@testable import ForgeUI

/// What `DeskView` hands down is made anew each time it's drawn.
@MainActor @Suite(.serialized)
struct HandedTests {
    @Observable final class Seen {
        var draws = 0
        @ObservationIgnored var reads = 0
    }

    private struct Hands: View {
        let seen: Seen

        var body: some View {
            let draws = seen.draws
            Reads(seen: seen)
                .environment(\.run, Handed { _, _ in "\(draws)" })
                .environment(\.enlarge, Handed { _ in _ = draws })
                .environment(\.chooseForge, Handed { _ = draws })
                .environment(\.startForge) { "\(draws)" }
        }
    }

    private struct Reads: View {
        let seen: Seen

        @Environment(\.run) private var run
        @Environment(\.enlarge) private var enlarge
        @Environment(\.chooseForge) private var chooseForge
        @Environment(\.startsForge) private var startForge

        var body: some View {
            seen.reads += 1
            #expect(chooseForge != nil && startForge != nil)
            return Color.clear
        }
    }

    @Test func whoReadsItIsntDrawnAgainWithWhoHandsItDown() async throws {
        let seen = Seen()
        let host = NSHostingView(rootView: Hands(seen: seen))
        host.frame = CGRect(x: 0, y: 0, width: 100, height: 100)
        for _ in 0..<6 {
            seen.draws += 1
            host.layoutSubtreeIfNeeded()
            try await Task.sleep(for: .milliseconds(20))
        }
        // SwiftUI draws it a second time and no more; a closure's reader is
        // drawn each time.
        #expect(seen.draws == 6 && seen.reads <= 2)
    }
}
