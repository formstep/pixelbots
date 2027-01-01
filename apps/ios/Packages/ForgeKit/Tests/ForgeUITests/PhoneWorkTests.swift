import ForgeText
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor
@Suite(.serialized) struct PhoneWorkTests {
    @Test func projectHasWorkNotBoardColumnsOrFiles() async throws {
        let demo = try await Demo()
        let at = Whereabouts()
        at.tap(.projects)
        at.push(.project("shop"))
        for setting in [Setting.dark, .light] {
            if at.tab != .projects { at.tap(.projects) }
            let stage = try await Stage(
                PushedScreen(session: demo.session, place: .project("shop"), tab: .projects),
                of: demo.session, setting, at, at: .project("shop"))
            let heard = try await stage.heard()
            try stage.picture().keep("phone-project-\(setting.name)")
            #expect(heard.contains { $0.label == "Now" })
            #expect(!heard.contains { $0.label == "All 1" }, "all of the result is already shown")
            #expect(Symbol.phoneChat.share == Fixed.buttonSymbol, "Talk uses the standard button icon size")
            #expect(!heard.contains { $0.label.hasPrefix("In progress ") || $0.label == "About" || $0.label == "Files" })
            #expect(!heard.contains { $0.role == "AXTextField" })
            let talk = try #require(heard.first { $0.label == "Talk about shop" })
            demo.store.chat(.lead).draft = "keep these words"
            talk.press()
            #expect(demo.store.chat(.lead).draft == "shop keep these words")
            #expect(demo.store.chat(.lead).outgoing.isEmpty)
        }
    }

    @Test func allNextOpensTheActualCompleteListWithinThisTab() async throws {
        let demo = try await Demo()
        let at = Whereabouts()
        at.tap(.projects)
        at.push(.project("shop"))
        let stage = try await Stage(
            PushedScreen(session: demo.session, place: .project("shop"), tab: .projects),
            of: demo.session, .dark, at, at: .project("shop"))
        let next = try #require(demo.store[board: "shop"].value).cards.filter {
            [.known(.backlog), .known(.ready)].contains($0.shownIn.actsAs) && !$0.waitsForYou
        }
        try #require(try await stage.heard().first { $0.label == "All \(next.count)" }).press()
        #expect(at.open[.projects] == [.project("shop"), .next("shop")])
        let whole = try await Stage(
            PushedScreen(session: demo.session, place: .next("shop"), tab: .projects),
            of: demo.session, .dark, at, at: .next("shop"))
        #expect(PhoneProjectWork(try #require(demo.store[board: "shop"].value)).next.count == next.count)
        try await whole.scroll()
        let picture = try whole.picture()
        let besideBack = CGRect(x: Space.l + Space.tap, y: Setting.dark.head,
                                width: Setting.dark.screen.width - Space.l * 2 - Space.tap,
                                height: Space.tap)
        #expect(picture.isOnly(.canvas, in: besideBack), "the navigation bar hides scrolled rows")
        try picture.keep("phone-next-end-dark")
    }

    @Test func waitingWorkStaysInNowEvenInADoneOrNextColumn() throws {
        let board = try Wire.decode(BoardInfo.self, from: Data("""
        {"columns": [], "cards": [
          {"number": 1, "column": "done", "title": "Waiting", "priority": "normal", "updated_at_ms": 1, "standing": "asks_you"},
          {"number": 2, "column": "backlog", "title": "Waiting too", "priority": "normal", "updated_at_ms": 1, "standing": "finished"},
          {"number": 3, "column": "ready", "title": "Next", "priority": "normal", "updated_at_ms": 1},
          {"number": 4, "column": "done", "title": "Finished", "priority": "normal", "updated_at_ms": 1},
          {"number": 5, "column": "future", "place": {"column":{"id":"future","name":"Future","as":"future"}}, "title": "Unknown", "priority": "normal", "updated_at_ms": 1}
        ]}
        """.utf8))
        let work = PhoneProjectWork(board)
        #expect(Set(work.now.map(\.number)) == [1, 2, 5])
        #expect(work.next.map(\.number) == [3])
        #expect(PhoneProjectWork.second(board.cards[0]).spoken == "needs you")
        #expect(!PhoneProjectWork.second(board.cards[4]).spoken.contains("finished"))
    }

    @Test func stoppingIsOffWhenTheMacIsAwayAndNeverStopsAtFirstTap() async throws {
        let link = StagedLink()
        let demo = try await Demo(link: link)
        let stage = try await Stage(
            PushedScreen(session: demo.session, place: .card(83), tab: .projects),
            of: demo.session, .dark, at: .card(83))
        let stop = try #require(try await stage.heard().first { $0.label == "Stop backend-developer" })
        #expect(stop.isOn)
        stop.press()
        try await stage.settle()
        #expect(!link.calls.contains(.runCancel))
        link.lose(.offline)
        let away = try await Stage(
            PushedScreen(session: demo.session, place: .card(83), tab: .projects),
            of: demo.session, .dark, at: .card(83))
        #expect(try await away.heard().first { $0.label == "Stop backend-developer" }?.isOn == false)
        #expect(!link.calls.contains(.runCancel))
        try away.picture().keep("phone-work-away-dark")
    }

    @Test func aLegacyNotYetWriteStillFindsAPromptWithoutSending() async throws {
        let demo = try await Demo()
        let at = Whereabouts()
        demo.store.chat(.lead).draft = "keep these words"
        // Existing ask pages use this route for Not yet. The work page must
        // take it to the single prompt, not leave focus on a page with none.
        at.write(on: .card(83))
        let stage = try await Stage(
            PushedScreen(session: demo.session, place: .card(83), tab: .chats),
            of: demo.session, .dark, at, at: .card(83))
        try await stage.settle()
        #expect(at.tab == .chats)
        #expect(at.open[.chats] == [])
        #expect(demo.store.chat(.lead).draft == "#83 keep these words")
        #expect(demo.store.chat(.lead).outgoing.isEmpty)
        #expect(at.takesWords(for: .lead))
    }

    @Test func workHasOnePageAndItsTalkKeepsTheSourceStack() async throws {
        let demo = try await Demo()
        let at = Whereabouts()
        at.tap(.projects)
        at.push(.project("shop"))
        at.push(.card(83))
        for setting in [Setting.dark, .light] {
            if at.tab != .projects { at.tap(.projects) }
            let stage = try await Stage(
                PushedScreen(session: demo.session, place: .card(83), tab: .projects),
                of: demo.session, setting, at, at: .card(83))
            let heard = try await stage.heard()
            try stage.picture().keep("phone-work-\(setting.name)")
            #expect(!heard.contains { $0.role == "AXTextField" })
            let talk = try #require(heard.first { $0.label == "Talk about this" })
            demo.store.chat(.lead).draft = "keep the header"
            talk.press()
            #expect(demo.store.chat(.lead).draft == "#83 keep the header")
            #expect(demo.store.chat(.lead).outgoing.isEmpty)
            #expect(at.open[.projects] == [.project("shop"), .card(83)])
        }
    }
}
