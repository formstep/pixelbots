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

    @Test func failedWorkHasALatestUpdateAndItsState() async throws {
        let (stage, _) = try await stage("card:84")
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label == "Latest update" })
        #expect(heard.contains { $0.label == "Status: failed" })
        #expect(heard.contains { $0.label == "Assigned to: backend-developer" && $0.role == "AXButton" })
        #expect(heard.contains { $0.label.hasPrefix("backend-developer,") && $0.label.contains(":") })
    }

    @Test func aBlockerOpensTheOriginalCardWithoutInventingAnUpdate() async throws {
        let (stage, _) = try await stage("card:88")
        let heard = try await stage.heard()
        #expect(!heard.contains { $0.label == "Latest update" })
        let link = try #require(heard.first { $0.role == "AXButton" && $0.label == "Blocked by: #83" })
        link.press()
        try await stage.settle()
        #expect(try await stage.heard().contains { $0.label.contains("#83, original card") })
    }

    @Test func chatNamesThePageAndTheRepliesIdentifyTheLead() async throws {
        let (stage, _) = try await stage("chat")
        let heard = try await stage.heard()
        #expect(heard.filter { $0.role == "AXHeading" && $0.label == "Chat" }.count == 1)
        #expect(heard.contains { $0.role == "AXHeading" && $0.label.hasPrefix("lead,") && $0.label.contains(":") })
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

    @Test func knowledgeIsIndependentOfSettingsAndNeitherHasAPrompt() async throws {
        let (stage, _) = try await stage("settings")
        try await stage.scroll(widerThan: Desk.sidebar.most)
        let heard = try await stage.heard()
        for group in ["What bots may do", "Memory", "Usage", "Used today"] {
            #expect(!heard.contains { $0.label == group }, "\(group)")
        }
        #expect(!heard.contains { $0.role == "AXTextField" })
        #expect(!heard.contains { $0.label == "Knowledge" })
        let (knowledge, _) = try await self.stage("knowledge")
        let reading = try await knowledge.heard()
        #expect(reading.contains { $0.label == "Knowledge" && $0.role == "AXHeading" })
        #expect(!reading.contains { $0.label == "Settings" && $0.role == "AXButton" })
        #expect(!reading.contains { $0.role == "AXTextField" && $0.label.hasPrefix("Write") })
    }

    @Test func workFromALinkHasNoFactsOrRunAndItsPromptWritesAboutIt() async throws {
        let (stage, session) = try await stage("card:83")
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label.contains("Semicolons, not commas") })
        #expect(heard.contains { $0.label.contains("#83") })
        #expect(heard.contains { $0.label == "Now" })
        #expect(heard.contains { $0.label == "Stop" })
        #expect(heard.contains { $0.role == "AXTextField" && $0.label == "Write about this" })
        for word in ["Status", "Last run", "Last change", "With"] {
            #expect(!heard.contains { $0.label == word })
        }
        #expect(session.shown?.chat(.lead).draft.isEmpty == true)
    }

    @Test func finishedWorkUsesTheResultTitleAndShowsWhatWasTriedAndAsked() async throws {
        let session = Session(link: FinishedDeskLink(), clock: .demo())
        let stage = try await Stage(DeskView(session: session, opening: "card:80"), of: session, window)
        try await until { session.shown?[card: 80].value != nil }
        try await Task.sleep(for: .milliseconds(800))
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label.contains("You can now refund single things") })
        let number = try #require(heard.first { $0.role == "AXButton" && $0.label == "Open card #80" })
        #expect(heard.contains { $0.label == "What was tried" })
        #expect(heard.contains { $0.label == "Details" })
        #expect(!heard.contains { $0.label == "Stop" })
        number.press()
        try await stage.settle()
        let original = try await stage.heard()
        #expect(original.contains { $0.label.hasPrefix("Refund a part of an order") })
        #expect(!original.contains { $0.label == "What was tried" })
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

    @Test func projectFilesShowTheirSourceCards() async throws {
        let (stage, _) = try await stage("files:shop")
        let heard = try await stage.heard()
        let file = try #require(heard.first { $0.role == "AXButton" && $0.label.contains("export-sample.csv") })
        let number = try #require(heard.first { $0.role == "AXButton" && $0.label == "Open card #83" })
        #expect(file.frame.contains(CGPoint(x: number.frame.midX, y: number.frame.midY)))
        #expect(number.frame.minX > file.frame.minX)
        #expect(number.frame.midY < file.frame.midY)
        #expect(number.frame.height < file.frame.height)
        let unlinked = try #require(heard.first { $0.label.contains("brand-words.md") })
        #expect(!heard.contains { $0.label.hasPrefix("Open card #") && unlinked.frame.minY...unlinked.frame.maxY ~= $0.frame.midY })
        file.press()
        try await stage.settle()
        let selected = try await stage.heard()
        #expect(selected.contains { $0.label == "Card 83" })
        try #require(selected.first { $0.label == "Open card #80" }).press()
        try await stage.settle()
        #expect(try await stage.heard().contains { $0.label.hasPrefix("Refund a part of an order #80,") })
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
        #expect(heard.contains { $0.role == "AXButton" && $0.label == "Open card #75" })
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

    @Test func aBotHasATimelineAndAPromptOfItsOwn() async throws {
        let (stage, session) = try await stage("bot:backend-developer")
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label == "Now" })
        #expect(!heard.contains { $0.role == "AXRadioButton" })
        #expect(heard.contains { $0.role == "AXTextField" && $0.label == "Write to backend-developer" })
        #expect(session.shown?.chat(.lead).draft.isEmpty == true)
    }

    @Test func aProjectIsNowNextAndFilesAndItsPromptWritesAboutIt() async throws {
        let (stage, session) = try await stage("project:shop")
        let heard = try await stage.heard()
        for name in ["Now", "Next", "Files", "Semicolons, not commas"] {
            #expect(heard.contains { $0.label.contains(name) }, "\(name)")
        }
        #expect(heard.contains { $0.role == "AXTextField" && $0.label == "Write about shop" })
        #expect(heard.contains { $0.role == "AXButton" && $0.label == "Open card #83" })
        #expect(!heard.contains { $0.label == "Board" || $0.label == "Chat" && $0.role == "AXRadioButton" })
        #expect(session.shown?.chat(.lead).draft.isEmpty == true)
    }
}
#endif
