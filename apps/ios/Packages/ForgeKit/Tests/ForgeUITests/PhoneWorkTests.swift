import ForgeText
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor
@Suite(.serialized) struct PhoneWorkTests {
    @Test func originalCardsShowBlockersAndOmitTheFollowingCards() async throws {
        let demo = try await Demo()
        let at = Whereabouts()
        at.tap(.projects)
        for number in [84, 83, 88] {
            let place = Place.originalCard(number)
            at.push(place)
            let stage = try await Stage(
                PushedScreen(session: demo.session, place: place, tab: .projects),
                of: demo.session, .dark, at, at: place)
            let heard = try await stage.heard()
            #expect(!heard.contains { $0.label == "Then" || $0.label == "Open card #91" })
            if number == 84 {
                #expect(heard.contains { $0.label.contains("failed") })
            } else if number == 88 {
                #expect(heard.contains { $0.label == "Status: waits for cards" })
                #expect(heard.contains { $0.label == "Column: Ready" })
                #expect(heard.contains { $0.label == "Waits for" })
                let first = try #require(heard.first { $0.role == "AXButton" && $0.label == "Open card #83" })
                first.press()
                #expect(at.open[.projects]?.last == .originalCard(83))
            }
        }
    }

    @Test func untitledWorkDoesNotRepeatTheNumber() {
        #expect(InlineCardTitle.name("#83", number: 83) == "Card")
        #expect(InlineCardTitle.name("", number: 83) == "Card")
        #expect(InlineCardTitle.name("#83", number: 84) == "#83")
        #expect(InlineCardTitle.name("Work in Chat", number: nil) == "Work in Chat")
    }

    @Test func aPastRunGroupsItsTimeWithItsStatusAndKeepsTheOutcomeBelow() async throws {
        let demo = try await Demo()
        let stage = try await Stage(
            PhoneWorkLine(
                title: "Retry payment", second: SecondLine(.status(.failed), .words("The bank was offline.")),
                look: nil, hasFace: false, time: "09:58"),
            of: demo.session)
        let heard = try await stage.heard()
        let title = try #require(heard.first { $0.label == "Retry payment" })
        let status = try #require(heard.first { $0.label == "failed" })
        let time = try #require(heard.first { $0.label == "09:58" })
        let outcome = try #require(heard.first { $0.label == "The bank was offline." })
        #expect(status.frame.minY >= title.frame.maxY)
        #expect(abs(time.frame.midY - status.frame.midY) < Space.xs)
        #expect(outcome.frame.minY >= max(status.frame.maxY, time.frame.maxY))
    }

    @Test func workingRowsShowGreenTilesEvenWithReducedMotion() async throws {
        let demo = try await Demo()
        for reduced in [true, false] {
            let at = Whereabouts()
            at.tap(.projects)
            at.push(.project("shop"))
            let stage = try await Stage(
                PushedScreen(session: demo.session, place: .project("shop"), tab: .projects)
                    .environment(\.appearsActive, true),
                of: demo.session, Setting.dark.with { $0.isStill = reduced }, at, at: .project("shop"))
            let heard = try await stage.heard()
            let working = heard.filter { $0.role == "AXButton" && $0.label.contains("is working") }
            #expect(working.count == 2)
            #expect(stage.movingTiles == (reduced ? 0 : 2))
            #expect(!stage.tilesTakeClicks)
            if reduced {
                let picture = try stage.picture()
                for row in working {
                    #expect(picture.has(.good, in: row.frame))
                }
            }
        }
    }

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
            #expect(heard.contains { $0.label.contains("Semicolons, not commas") })
            for (title, number) in [("Semicolons, not commas", 83), ("Check the file in Excel", 85)] {
                let row = try #require(heard.first { $0.role == "AXButton" && $0.label.contains(title) })
                let link = try #require(heard.first { $0.label == "Open card #\(number)" })
                #expect(row.frame.contains(CGPoint(x: link.frame.midX, y: link.frame.midY)))
                #expect(link.frame.minX > row.frame.minX + Space.lead + Phone.workGap)
            }
            #expect(!heard.contains { $0.label == "All 1" }, "all of the result is already shown")
            #expect(!heard.contains { $0.label.hasPrefix("In progress ") || $0.label == "About" || $0.label == "Files" })
            #expect(heard.contains { $0.role == "AXTextField" && $0.label == "Write about shop" })
        }
    }

    @Test func aWaitingNumberOpensTheCardAndTheRowStillOpensItsQuestion() async throws {
        let demo = try await Demo()
        let at = Whereabouts()
        at.tap(.projects)
        at.push(.project("shop"))
        let stage = try await Stage(
            PushedScreen(session: demo.session, place: .project("shop"), tab: .projects),
            of: demo.session, .dark, at, at: .project("shop"))
        let heard = try await stage.heard()
        let row = try #require(heard.first { $0.role == "AXButton" && $0.label.contains("Check the file in Excel") })
        let number = try #require(heard.first { $0.role == "AXButton" && $0.label == "Open card #85" })
        #expect(number.frame.width >= Space.tap && number.frame.height >= Space.tap)
        #expect(number.frame.midX > row.frame.midX)
        number.press()
        #expect(at.open[.projects] == [.project("shop"), .originalCard(85)])
        #expect(at.tab == .projects && !at.wantsQuestions)
        at.open[.projects] = [.project("shop")]
        row.press()
        #expect(at.tab == .chats && at.wantsQuestions)
        let ask = try #require(demo.store.waitingAsks.first { demo.store.place(of: $0).card == 85 })
        #expect(at.ask == ask.id)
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
        let work = PhoneProjectWork(try #require(demo.store[board: "shop"].value))
        #expect(work.next.count == next.count)
        let first = try #require(work.next.first)
        let heard = try await whole.heard()
        #expect(heard.contains { $0.label.contains(first.title) })
        let number = try #require(heard.first { $0.label == "Open card #\(first.number)" })
        number.press()
        #expect(at.open[.projects]?.last == .originalCard(first.number))
        try await whole.scroll()
        let picture = try whole.picture()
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
        let heard = try await stage.heard()
        let now = try #require(heard.first { $0.label == "Now" })
        let stop = try #require(heard.first { $0.label == "Stop backend-developer" })
        #expect(stop.isOn)
        #expect(stop.role == "AXButton" && stop.frame.height >= Space.tap)
        #expect(stop.frame.minX > now.frame.maxX)
        #expect(stop.frame.minY <= now.frame.midY && now.frame.midY <= stop.frame.maxY)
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
            #expect(heard.contains { $0.role == "AXTextField" && $0.label == "Write about this" })
            #expect(at.open[.projects] == [.project("shop"), .card(83)])
        }
    }
}
