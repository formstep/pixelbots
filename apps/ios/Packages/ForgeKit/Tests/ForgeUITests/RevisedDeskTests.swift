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

    @Test(arguments: [("files:shop", "Files"), ("done:shop", "Done"), ("card:80", "Result")])
    func readerHeadingsIdentifyTheirPage(_ opening: String, heading: String) async throws {
        let (stage, _) = try await stage(opening)
        let heard = try await stage.heard()
        #expect(heard.contains { $0.role == "AXHeading" && $0.label == heading && $0.frame.minY < Space.tap })
    }

    @Test func aRunOpensTheSameProjectAndHeaderAsItsCard() async throws {
        let (stage, _) = try await stage("run:151")
        let heard = try await stage.heard()
        #expect(heard.contains { $0.role == "AXHeading" && $0.label == "Card" })
        #expect(heard.contains { $0.label == "shop" && $0.isSelected })
    }

    @Test func aStoppedRoutineExplainsItsFailureSeparately() async throws {
        let (stage, _) = try await stage("routines")
        let heard = try await stage.heard()
        #expect(heard.filter { $0.label == "Routines" }.count == 1)
        #expect(heard.contains { $0.label == "Stopped after repeated failures" })
    }

    @Test func openingChatSettlesAtTheNewestMessage() async throws {
        let (stage, session) = try await stage("chat")
        await session.settled()
        try await Task.sleep(for: .seconds(1))
        try await stage.settle()
        let heard = try await stage.heard()
        try stage.picture().keep("desk-chat-settled")
        #expect(!heard.contains { $0.label == "To the newest message" })
    }

    @Test func quietBotsAreNamedAndFoldIndependentlyOfProjects() async throws {
        let (stage, _) = try await stage("chat")
        let before = try await stage.heard()
        let quiet = try #require(before.first { $0.role == "AXButton" && $0.label == "code-reviewer" })
        #expect(quiet.frame.width > Space.tap)
        let busy = try #require(before.first {
            $0.role == "AXButton" && $0.label.hasPrefix("backend-developer,") && $0.frame.minX < Desk.sidebar.most
        })
        #expect(busy.frame.width > Space.tap)
        let fold = try #require(before.first { $0.label == "1 quiet bot" })
        fold.press()
        let folded = try await stage.heard()
        #expect(!folded.contains { $0.label == "code-reviewer" })
        #expect(folded.contains { $0.label.hasPrefix("tester,") })
        #expect(folded.contains { $0.label == "4 quiet projects" && $0.value == "closed" })
        try #require(folded.first { $0.label == "1 quiet bot" }).press()
        try #require(try await stage.heard().first { $0.label == "code-reviewer" }).press()
        try await stage.settle()
        let after = try await stage.heard()
        let same = try #require(after.first { $0.role == "AXButton" && $0.label == "code-reviewer" && $0.frame.minX < Desk.sidebar.most })
        #expect(same.frame == quiet.frame && same.isSelected)
        #expect(after.contains { $0.label.hasPrefix("backend-developer,") && $0.frame == busy.frame })
    }

    @Test func aBotOfAnotherProjectThatNeedsYouIsVisible() async throws {
        let (stage, _) = try await stage("project:mobile till")
        let tester = try #require(try await stage.heard().first {
            $0.role == "AXButton" && $0.label.hasPrefix("tester,") && $0.frame.maxX <= Desk.sidebar.most
        })
        #expect(tester.label.contains("needs you"))
        #expect(tester.frame.width > Space.tap)
    }

    @Test func chatNamesTheRenamedLeadAndStaysFixedWhileProjectsScroll() async throws {
        let (stage, _) = try await stage("chat", lead: "captain", projects: 40)
        let heard = try await stage.heard()
        let before = try #require(heard.first { $0.role == "AXButton" && $0.label.hasPrefix("Chat, captain,") }, "\(heard.map { "\($0.role) \($0.label)" })")
        #expect(try await stage.scroll(by: 500, narrowerThan: Desk.sidebar.most) > 0)
        let after = try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label.hasPrefix("Chat, captain,") })
        #expect(before.frame == after.frame)
        #expect(try await stage.heard().filter { $0.role == "AXButton" && $0.label.hasPrefix("Chat, captain,") }.count == 1)
        after.press()
        #expect(try await stage.heard().contains { $0.role == "AXTextField" })
    }

    @Test func chatReturnsFromWorkEvenWhenChatWasTheRoot() async throws {
        let (stage, session) = try await stage("card:83")
        let store = try #require(session.shown)
        store.chat(.lead).draft = "keep this draft"
        let before = try await stage.heard()
        #expect(before.contains { $0.label == "Write about this" })
        try #require(before.first { $0.label.hasPrefix("Chat, lead,") }).press()
        let after = try await stage.heard()
        #expect(after.contains { $0.label.hasPrefix("Chat, lead,") && $0.isSelected })
        #expect(!after.contains { $0.label == "Write about this" })
        #expect(store.chat(.lead).draft == "keep this draft")
    }

    @Test func theHeaderClearsTheWindowEdgeAndLinesUpWithTheSidebar() async throws {
        for (place, title) in [("chat", "Chat"), ("settings", "Settings"), ("knowledge", "Knowledge")] {
            let (stage, _) = try await stage(place)
            let heard = try await stage.heard()
            let heading = try #require(heard.first { $0.role == "AXHeading" && $0.label == title })
            let toggle = try #require(heard.first { $0.label == "Show or hide the sidebar" })
            #expect(abs(heading.frame.midY - (Space.l + Desk.head / 2)) <= 1)
            #expect(abs(heading.frame.midY - toggle.frame.midY) <= 1)
            toggle.press()
            let hidden = try await stage.heard()
            let moved = try #require(hidden.first { $0.role == "AXHeading" && $0.label == title })
            let show = try #require(hidden.first { $0.label == "Show or hide the sidebar" })
            #expect(moved.frame.midY == heading.frame.midY)
            #expect(show.frame.minY >= Space.l)
            #expect(abs(show.frame.midY - moved.frame.midY) <= 1)
        }
    }

    @Test func theBackButtonSharesTheChatHeaderInset() async throws {
        let (stage, _) = try await stage("project:shop")
        let before = try await stage.heard()
        try #require(before.first { $0.role == "AXButton" && $0.label.hasPrefix("Semicolons, not commas") }).press()
        let shown = try await stage.heard()
        let back = try #require(shown.first {
            $0.role == "AXButton" && $0.label == "shop" && $0.frame.minY < Space.tap
        })
        let toggle = try #require(shown.first { $0.label == "Show or hide the sidebar" })
        #expect(back.frame.size == CGSize(width: Desk.answer, height: Desk.answer))
        #expect(back.frame.minY >= Space.l)
        #expect(back.frame.minX >= Desk.sidebar.ideal + Space.xxl)
        #expect(abs(back.frame.midY - toggle.frame.midY) <= 1)
        try stage.picture().keep("mac-back")
        toggle.press()
        let hidden = try await stage.heard()
        let moved = try #require(hidden.first {
            $0.role == "AXButton" && $0.label == "shop" && $0.frame.minY < Space.tap
        })
        let show = try #require(hidden.first { $0.label == "Show or hide the sidebar" })
        #expect(moved.frame.size == back.frame.size)
        #expect(moved.frame.midY == back.frame.midY)
        #expect(moved.frame.minX >= show.frame.maxX + Space.s)
        try stage.picture().keep("mac-back-hidden")
    }

    @Test func projectAndTeamHeadingsStartAtTheSameHeight() async throws {
        let (stage, _) = try await stage("project:shop")
        let project = try #require(try await stage.heard().first { $0.role == "AXHeading" && $0.label == "shop" })
        try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label == "Bots" }).press()
        let screen = try await stage.heard()
        let team = try #require(screen.first { $0.label == "Bots" && $0.frame.minX >= Desk.sidebar.ideal })
        #expect(project.frame.origin == team.frame.origin)
    }

    @Test func aProjectHasNowDoneNextFilesAndAllLinks() async throws {
        let (stage, _) = try await stage("project:shop")
        let heard = try await stage.heard()
        for part in ["Now", "Done", "Next", "Files"] {
            #expect(heard.contains { $0.role == "AXHeading" && $0.label == part }, "\(part)")
        }
        for link in ["Done, all 3", "Next, all 13", "Files, all 7"] {
            #expect(heard.contains { $0.role == "AXButton" && $0.label == link }, "\(link)")
        }
        #expect(heard.filter { $0.role == "AXTextField" }.map(\.label) == ["Write about shop"])
        #expect(!heard.contains { $0.label.contains("LFLF") })
        #expect(heard.contains { $0.label.contains("Tax rates for 2026") })
        #expect(heard.contains { $0.role == "AXButton" && $0.label == "Open card #88" })
        #expect(heard.contains { $0.label.contains("You can now refund") })
        #expect(heard.contains { $0.role == "AXButton" && $0.label == "Open card #80" })
        try #require(heard.first { $0.label == "Done, all 3" }).press()
        try await stage.settle()
        let result = try #require(try await stage.heard().first {
            $0.role == "AXButton" && $0.label.contains("You can now refund single things")
        })
        result.press()
        try await stage.settle()
        #expect(try await stage.heard().contains { $0.label == "Open card #80" })
    }

    @Test func workNamesItsProjectAndBotAndBackNamesTheOrigin() async throws {
        let (stage, _) = try await stage("project:shop")
        try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label.hasPrefix("Semicolons, not commas") }).press()
        var heard = try await stage.heard()
        #expect(heard.contains { $0.role == "AXButton" && $0.label == "Project: shop" && $0.frame.minX >= Desk.sidebar.ideal })
        let bot = try #require(heard.first {
            $0.role == "AXButton" && $0.label == "Assigned to: backend-developer" && $0.frame.minX >= Desk.sidebar.ideal
        })
        bot.press()
        heard = try await stage.heard()
        let back = try #require(heard.first {
            $0.role == "AXButton" && $0.label == "Semicolons, not commas" && $0.frame.minY < Space.tap
        })
        back.press()
        let returned = try await stage.heard()
        #expect(returned.contains {
            $0.role == "AXButton" && $0.label == "shop" && $0.frame.minY < Space.tap && $0.frame.minX >= Desk.sidebar.ideal
        }, "\(returned.map { "\($0.role) \($0.label) \($0.frame)" })")
    }

    @Test func allDoneReturnsToTheSameProjectPosition() async throws {
        let (stage, _) = try await stage("project:shop")
        try await stage.scroll(by: 80, widerThan: Desk.sidebar.most)
        let before = try #require(try await stage.heard().first { $0.role == "AXHeading" && $0.label == "Done" })
        try #require(try await stage.heard().first { $0.label == "Done, all 3" }).press()
        let opened = try await stage.heard()
        let back = try #require(opened.first {
            $0.role == "AXButton" && $0.label == "shop" && $0.frame.minY < Space.tap && $0.frame.minX >= Desk.sidebar.ideal
        }, "\(opened.map { "\($0.role) \($0.label) \($0.frame)" })")
        back.press()
        let after = try #require(try await stage.heard().first { $0.role == "AXHeading" && $0.label == "Done" })
        #expect(before.frame == after.frame)
    }

    @Test func aBackdropHitIsOutsideThePictureNotOnIt() {
        let image = CGRect(x: 24, y: 48, width: 800, height: 500)
        #expect(!EnlargedView.isOutside(CGPoint(x: 400, y: 300), image: image))
        #expect(EnlargedView.isOutside(CGPoint(x: 4, y: 4), image: image))
        #expect(EnlargedView.isOutside(CGPoint(x: 400, y: 890), image: image))
    }

    @Test func aPictureTurnsWithArrowsAndClosesWithoutLeavingTheWork() async throws {
        let (stage, _) = try await stage("card:80")
        let before = try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label == "Before" })
        before.press()
        #expect(try await stage.heard().contains { $0.role == "AXHeading" && $0.label == "Before" })
        try stage.press(124)
        #expect(try await stage.heard().contains { $0.role == "AXHeading" && $0.label == "After" })
        try stage.press(53, [], "\u{1B}")
        #expect(try await !stage.heard().contains { $0.role == "AXHeading" && $0.label == "After" })
        #expect(try await stage.heard().contains { $0.label.contains("You can now refund single things") })
    }

    @Test func aProjectHasATrueCountRatherThanGuessingFromAFactoryWindow() async throws {
        let link = RevisedDeskLink(fullResults: true)
        let session = Session(link: link, clock: .demo())
        let stage = try await Stage(DeskView(session: session, opening: "project:shop"), of: session, window)
        try await until { session.shown?.shelf[results: "shop", before: nil].value != nil }
        #expect(link.resultLimit == 200)
        let heard = try await stage.heard()
        #expect(heard.contains { $0.role == "AXButton" && $0.label == "Done, all 3" })
        #expect(!heard.contains { $0.role == "AXButton" && $0.label == "Done, all" })
    }

    @Test func onlyTheFirstSentenceOfTheBriefIsShown() {
        #expect(DeskProjectWords.firstSentence("First sentence. Second sentence.\n\nThird.") == "First sentence.")
    }
}
#endif
