#if os(macOS)
import ForgeDemo
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor
@Suite(.serialized) struct RevisedDesk {
    private let window = Setting(name: "revised", screen: CGSize(width: 1_440, height: 900), foot: 0, head: 0)

    private func stage(_ place: String, lead: String = "lead", projects: Int = 0) async throws -> (Stage, Session) {
        let session = Session(link: RevisedDeskLink(lead: lead, projects: projects), clock: .demo())
        let stage = try await Stage(DeskView(session: session, opening: place), of: session, window)
        try await until { session.shown?.bots.value != nil && session.shown?.asks.value != nil }
        try await Task.sleep(for: .milliseconds(700))
        try await stage.settle()
        return (stage, session)
    }

    @Test func aQuietBotIsSmallAndOpeningItKeepsTheListAsItWas() async throws {
        let (stage, _) = try await stage("chat")
        let before = try await stage.heard()
        let quiet = try #require(before.first { $0.role == "AXButton" && $0.label == "reviewer" })
        #expect(quiet.frame.width <= Space.tap)
        let busy = try #require(before.first { $0.role == "AXButton" && $0.label.hasPrefix("developer,") })
        #expect(busy.frame.width > Space.tap)
        quiet.press()
        try await stage.settle()
        let after = try await stage.heard()
        let same = try #require(after.first { $0.role == "AXButton" && $0.label == "reviewer" && $0.frame.minX < Desk.sidebar.most })
        #expect(same.frame == quiet.frame)
        #expect(after.contains { $0.label.hasPrefix("developer,") && $0.frame == busy.frame })
    }

    @Test func aBotOfAnotherProjectThatNeedsYouIsStillLarge() async throws {
        let (stage, _) = try await stage("project:mobile till")
        let qa = try #require(try await stage.heard().first {
            $0.role == "AXButton" && $0.label.hasPrefix("qa,") && $0.frame.maxX <= Desk.sidebar.most
        })
        #expect(qa.label.contains("needs you"))
        #expect(qa.frame.width > Space.tap)
    }

    @Test func theRenamedLeadStaysFixedWhileProjectsScroll() async throws {
        let (stage, _) = try await stage("chat", lead: "captain", projects: 40)
        let before = try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label.hasPrefix("captain, chat,") })
        #expect(try await stage.scroll(by: 500, narrowerThan: Desk.sidebar.most) > 0)
        let after = try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label.hasPrefix("captain, chat,") })
        #expect(before.frame == after.frame)
        #expect(try await stage.heard().filter { $0.role == "AXButton" && $0.label.hasPrefix("captain") }.count == 1)
        after.press()
        #expect(try await stage.heard().contains { $0.role == "AXTextField" })
    }

    @Test func aProjectHasNowDoneNextFilesAndAllLinks() async throws {
        let (stage, session) = try await stage("project:shop")
        let heard = try await stage.heard()
        for part in ["Now", "Done", "Next", "Files"] {
            #expect(heard.contains { $0.role == "AXHeading" && $0.label == part }, "\(part)")
        }
        for link in ["Done, all 3", "Next, all 13", "Files, all 4"] {
            #expect(heard.contains { $0.role == "AXButton" && $0.label == link }, "\(link)")
        }
        #expect(!heard.contains { $0.role == "AXTextField" })
        #expect(!heard.contains { $0.label.contains("LFLF") })
        try #require(heard.first { $0.label == "Done, all 3" }).press()
        try await until { session.shown?[card: 80].value != nil }
        #expect(try await stage.heard().contains { $0.label.contains("You can now refund single things") })
    }

    @Test func onlyTheFirstSentenceOfTheBriefIsShown() {
        #expect(DeskProjectWords.firstSentence("First sentence. Second sentence.\n\nThird.") == "First sentence.")
    }
}
#endif
