#if os(macOS)
import ForgeDemo
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor
@Suite(.serialized) struct SimpleDesk {
    private let window = Setting(name: "simple", screen: CGSize(width: 1_440, height: 900), foot: 0, head: 0)

    private func stage(_ place: String) async throws -> (Stage, Session) {
        let session = Session(link: DemoLink(hasPast: true), clock: .demo())
        let stage = try await Stage(DeskView(session: session, opening: place), of: session, window)
        try await until { session.shown?.bots.value != nil && session.shown?.asks.isSettled == true }
        try await Task.sleep(for: .milliseconds(700))
        try await stage.settle()
        return (stage, session)
    }

    @Test func aBotHasATimelineAndTalkOpensTheLeadChat() async throws {
        let (stage, session) = try await stage("bot:developer")
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label == "Now" })
        #expect(!heard.contains { $0.role == "AXTextField" || $0.role == "AXRadioButton" })
        try #require(heard.first { $0.label == "Talk to developer" }).press()
        try await stage.settle()
        #expect(session.shown?.chat(.lead).draft == "@developer ")
    }

    @Test func aProjectIsNowNextAndFilesAndOnlyChatHasAPrompt() async throws {
        let (stage, session) = try await stage("project:shop")
        let heard = try await stage.heard()
        for name in ["Now", "Next", "Files", "Semicolons, not commas", "Talk about shop"] {
            #expect(heard.contains { $0.label.contains(name) }, "\(name)")
        }
        #expect(!heard.contains { $0.role == "AXTextField" })
        #expect(!heard.contains { $0.label.contains("#83") })
        #expect(!heard.contains { $0.label == "Board" || $0.label == "Chat" && $0.role == "AXRadioButton" })
        try #require(heard.first { $0.label == "Talk about shop" }).press()
        try await stage.settle()
        #expect(session.shown?.chat(.lead).draft == "shop ")
        #expect(try await stage.heard().contains { $0.role == "AXTextField" })
    }
}
#endif
