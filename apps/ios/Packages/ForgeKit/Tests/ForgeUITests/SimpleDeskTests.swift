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

    @Test func theLeadIsNamedOnceAndNotOnEachMessage() async throws {
        let (stage, _) = try await stage("chat")
        let heard = try await stage.heard()
        #expect(heard.filter { $0.role == "AXHeading" && $0.label == "lead" }.count == 1)
        #expect(!heard.contains { $0.role == "AXHeading" && $0.label.hasPrefix("lead,") })
    }

    @Test func aQuestionRowHandsItsExactAskToChat() async throws {
        let demo = try await Demo()
        var opening: DeskConversation?
        let stage = try await Stage(
            DeskBot(session: demo.session, store: demo.store, bot: "tester")
                .environment(\.isDesk, true)
                .environment(\.deskConversation, Handed { opening = $0 }),
            of: demo.session, window)
        try await until { demo.store.asks.isSettled }
        let row = try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label.contains("needs you") })
        row.press()
        #expect(opening?.question == 41)
        #expect(opening?.words == "")
    }

    @Test func settingsKeepKnowledgeUsageAndBotDetailsWithoutPrompts() async throws {
        let (stage, _) = try await stage("settings")
        try await stage.scroll(widerThan: Desk.sidebar.most)
        let heard = try await stage.heard()
        for group in ["Knowledge", "What bots may do", "Memory", "Usage"] {
            #expect(heard.contains { $0.label == group }, "\(group)")
        }
        #expect(!heard.contains { $0.role == "AXTextField" })
        try #require(heard.first { $0.role == "AXButton" && $0.label == "Knowledge" }).press()
        let reading = try await stage.heard()
        #expect(reading.contains { $0.label == "Settings" && $0.role == "AXButton" })
        #expect(!reading.contains { $0.role == "AXTextField" && $0.label.hasPrefix("Write") })
    }

    @Test func workFromALinkHasNoPromptFactsOrRunAndTalkGoesToChat() async throws {
        let (stage, session) = try await stage("card:83")
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label.contains("Semicolons, not commas") })
        #expect(heard.contains { $0.label == "Now" })
        #expect(heard.contains { $0.label == "Stop" })
        #expect(!heard.contains { $0.role == "AXTextField" })
        for word in ["Status", "Last run", "Last change", "With"] {
            #expect(!heard.contains { $0.label == word })
        }
        try #require(heard.first { $0.label == "Talk about this" }).press()
        try await stage.settle()
        #expect(session.shown?.chat(.lead).draft == "#83 ")
    }

    @Test func finishedWorkUsesTheResultTitleAndShowsWhatWasTriedAndAsked() async throws {
        let session = Session(link: FinishedDeskLink(), clock: .demo())
        let stage = try await Stage(DeskView(session: session, opening: "card:80"), of: session, window)
        try await until { session.shown?[card: 80].value != nil }
        try await Task.sleep(for: .milliseconds(800))
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label.contains("You can now refund single things") })
        #expect(heard.contains { $0.label == "What was tried" })
        #expect(heard.contains { $0.label == "What was asked" })
        #expect(!heard.contains { $0.role == "AXTextField" || $0.label == "Stop" })
    }

    @Test func stoppingWorkUsesTheExistingCancelAndKeepsThePage() async throws {
        let (stage, session) = try await stage("card:83")
        try #require(try await stage.heard().first { $0.label == "Stop" }).press()
        try await until { stage.dialog != nil }
        #expect(session.shown?.runs(in: .card(83)).contains { $0.isActive } == true)
        try #require(try stage.dialogParts().buttons.first { $0.title == "Stop" }).performClick(nil)
        try await until { session.shown?.runs(in: .card(83)).allSatisfy { !$0.isActive } == true }
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label.contains("Semicolons, not commas") })
        #expect(!heard.contains { $0.label == "Stop" })
    }

    @Test func resultsOmitUnacceptedWork() async throws {
        let demo = try await Demo()
        let stage = try await Stage(DeskView(session: demo.session, opening: "done:shop"), of: demo.session, window)
        demo.store.show([.results])
        await demo.store.settled()
        try await stage.settle()
        #expect(demo.store.shelf.results.value?.contains { $0.card == 80 } == true)
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label.contains("Everybody who leaves an address") })
        #expect(!heard.contains { $0.label.contains("You can now refund single things") })
    }

    @Test func twoComparisonsFitAndEachPictureIs332Wide() async throws {
        let session = Session(link: FinishedDeskLink(), clock: .demo())
        let stage = try await Stage(DeskView(session: session, opening: "done:shop"), of: session, window)
        try await until { session.shown?.shelf[results: "shop", before: nil].value != nil }
        try await Task.sleep(for: .milliseconds(700))
        let pictures = try await stage.heard().filter { $0.role == "AXButton" && ["Before", "After"].contains($0.label) }
        #expect(pictures.count == 4)
        for picture in pictures {
            // AX includes the four-point hover veil beyond each image edge.
            #expect(abs(picture.frame.insetBy(dx: Space.xs, dy: 0).width - 332) < 1, "\(picture.frame)")
            #expect(picture.frame.maxY <= window.screen.height)
        }
        try stage.picture().keep("simple-results-dark")
    }

    @Test func aBotHasATimelineAndTalkOpensTheLeadChat() async throws {
        let (stage, session) = try await stage("bot:backend-developer")
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label == "Now" })
        #expect(!heard.contains { $0.role == "AXTextField" || $0.role == "AXRadioButton" })
        session.shown?.chat(.lead).draft = "keep these words"
        try #require(heard.first { $0.label == "Talk to backend-developer" }).press()
        try await stage.settle()
        #expect(session.shown?.chat(.lead).draft == "@backend-developer keep these words")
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
