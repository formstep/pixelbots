#if os(macOS)
import ForgeDemo
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

/// A bot's notes in the Mac app.
@MainActor
@Suite(.serialized) struct DeskMemories {
    @Test func theOnesThatWentComeWhenYouAsk() async throws {
        let session = Session(link: DemoLink(hasPast: true), clock: .demo())
        session.start()
        try await until { session.shown != nil }
        let store = try #require(session.shown)
        let at = Whereabouts()
        let stage = try await Stage(
            DeskMemory(session: session, store: store, bot: "backend-developer")
                .environment(\.isDesk, true).environment(at),
            of: session)
        try await until { store.shelf[memories: "backend-developer"].value != nil }
        let heard = { try await stage.heard().map(\.label) }
        #expect(try await heard().contains { $0.contains("learned on #85") })
        #expect(try await !heard().contains { $0.contains("separated by commas") })
        try #require(try await stage.heard().first { $0.label == "Show 1 gone lately" }).press()
        try await Task.sleep(for: .milliseconds(200))
        let after = try await heard()
        #expect(after.contains("Gone lately"))
        #expect(after.contains { $0.contains("separated by commas") })
        #expect(
            after.contains {
                $0.contains("replaced on #85")
                    && $0.contains("Now: Excel here needs semicolons")
            }, "\(after)")
        let card = try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label.contains("learned on #85") })
        card.press()
        #expect(at.open[at.tab]?.last == .originalCard(85))
        try stage.picture().keep("desk-gone-lately")
    }
}
#endif
