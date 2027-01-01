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
        let quiet = try #require(before.first { $0.role == "AXButton" && $0.label == "code-reviewer" })
        #expect(quiet.frame.width <= Space.tap)
        let busy = try #require(before.first {
            $0.role == "AXButton" && $0.label.hasPrefix("backend-developer,") && $0.frame.minX < Desk.sidebar.most
        })
        #expect(busy.frame.width > Space.tap)
        quiet.press()
        try await stage.settle()
        let after = try await stage.heard()
        let same = try #require(after.first { $0.role == "AXButton" && $0.label == "code-reviewer" && $0.frame.minX < Desk.sidebar.most })
        #expect(same.frame == quiet.frame)
        #expect(after.contains { $0.label.hasPrefix("backend-developer,") && $0.frame == busy.frame })
    }

    @Test func aBotOfAnotherProjectThatNeedsYouIsStillLarge() async throws {
        let (stage, _) = try await stage("project:mobile till")
        let tester = try #require(try await stage.heard().first {
            $0.role == "AXButton" && $0.label.hasPrefix("tester,") && $0.frame.maxX <= Desk.sidebar.most
        })
        #expect(tester.label.contains("needs you"))
        #expect(tester.frame.width > Space.tap)
    }

    @Test func theRenamedLeadStaysFixedWhileProjectsScroll() async throws {
        let (stage, _) = try await stage("chat", lead: "captain", projects: 40)
        let heard = try await stage.heard()
        let before = try #require(heard.first { $0.role == "AXButton" && $0.label.hasPrefix("captain, chat,") }, "\(heard.map { "\($0.role) \($0.label)" })")
        #expect(try await stage.scroll(by: 500, narrowerThan: Desk.sidebar.most) > 0)
        let after = try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label.hasPrefix("captain, chat,") })
        #expect(before.frame == after.frame)
        #expect(try await stage.heard().filter { $0.role == "AXButton" && $0.label.hasPrefix("captain") }.count == 1)
        after.press()
        #expect(try await stage.heard().contains { $0.role == "AXTextField" })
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
        try #require(heard.first { $0.label == "Done, all 3" }).press()
        try await stage.settle()
        #expect(try await stage.heard().contains { $0.label.contains("You can now refund single things") })
    }

    @Test func workNamesItsProjectAndBotAndBackNamesTheOrigin() async throws {
        let (stage, _) = try await stage("project:shop")
        try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label.hasPrefix("Semicolons, not commas") }).press()
        var heard = try await stage.heard()
        #expect(heard.contains { $0.role == "AXButton" && $0.label == "shop" && $0.frame.minX >= Desk.sidebar.ideal })
        let bot = try #require(heard.first {
            $0.role == "AXButton" && $0.label == "backend-developer" && $0.frame.minX >= Desk.sidebar.ideal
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
