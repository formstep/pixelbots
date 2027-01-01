import ForgeText
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized) struct PhoneReview {
    @Test func outsideResultsWarnBeforeTheirWordsInDoneAndTheCompleteList() async throws {
        let json = #"[{"card":75,"title":"Receipts","project":"shop","bot":"backend-developer","run":1,"words":"Receipts reach your mail.","tried":[],"tainted":true,"at_ms":1,"pictures":[]}]"#
        let demo = try await Demo(link: StagedLink(answers: [.resultList: json]))
        demo.store.show([.results, .card(75)])
        await demo.session.settled()
        for setting in [Setting.dark, .light] {
            let tile = try await Stage(PhoneProjectDone(store: demo.store, project: "shop", seen: demo.seen()), of: demo.session, setting)
            let heard = try await tile.heard()
            let warning = "Written after reading something from outside. Check it before you rely on it."
            #expect(heard.contains { $0.role == "AXButton" && $0.label.hasPrefix(warning) && $0.label.contains("Receipts reach") })
            try tile.picture().keep("review-done-outside-\(setting.name)")
            let list = try await Stage(ResultsScreen(session: demo.session, store: demo.store, project: "shop", tab: .projects), of: demo.session, setting, at: .projectResults("shop"))
            let rows = try await list.heard()
            let notice = try #require(rows.first { $0.label == warning })
            let words = try #require(rows.first { $0.role == "AXButton" && $0.label.contains("Receipts reach") })
            #expect(notice.frame.maxY <= words.frame.minY)
            try list.picture().keep("review-project-results-\(setting.name)")
        }
    }

    @Test func workLinksHaveSeparateCompleteTapSquares() async throws {
        let demo = try await Demo(link: FinishedDeskLink())
        demo.store.show([.results, .card(80)])
        await demo.session.settled()
        let detail = try #require(demo.store[card: 80].value)
        let result = demo.store.shelf.results.value?.first { $0.card == 80 }
        let stage = try await Stage(PhoneWorkHead(detail: detail, seen: demo.seen(), result: result), of: demo.session)
        let links = try await stage.heard().filter { $0.role == "AXButton" }
        let project = try #require(links.first { $0.label == "shop" })
        let bot = try #require(links.first { $0.label == "backend-developer" })
        for link in [project, bot] {
            #expect(link.frame.width >= Space.tap && link.frame.height >= Space.tap)
        }
        #expect(!project.frame.intersects(bot.frame))
    }

    @Test func aLinkedBotScrollsItsSelectedFaceIntoView() async throws {
        let demo = try await Demo()
        for setting in [Setting.dark, .light] {
            let whereabouts = Whereabouts()
            whereabouts.tap(.bots)
            let stage = try await Stage(PhoneBots(session: demo.session, store: demo.store, bot: "designer"), of: demo.session, setting, whereabouts)
            let face = try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label.hasPrefix("designer,") })
            #expect(face.frame.minX >= 0 && face.frame.maxX <= setting.screen.width)
            try stage.picture().keep("review-linked-bot-\(setting.name)")
        }
    }

    @Test func aQuestionRowNamesItsBotOnce() async throws {
        let demo = try await Demo()
        let stage = try await Stage(PhoneBots(session: demo.session, store: demo.store), of: demo.session)
        let heard = try await stage.heard()
        let face = try #require(heard.first { $0.role == "AXButton" && $0.label.hasPrefix("tester,") })
        let now = try #require(heard.first { $0.label == "Now" })
        // The strip reserves exactly its 92-point choice height. AX's
        // text/scroll alignment can add less than a line's inner leading.
        let gap = now.frame.minY - face.frame.maxY
        #expect(gap >= Space.xxl && gap <= Space.xxl + Space.m)
        let question = try #require(heard.first { $0.role == "AXButton" && $0.label.contains("Check the file in Excel") })
        #expect(question.label.components(separatedBy: "tester").count == 2)
        #expect(question.label.contains("needs you"))
    }

    @Test func aFullRequestNamesTheWorkAndAnUnavailableNameHasAFallback() async throws {
        let demo = try await Demo()
        demo.store.show([.card(80)])
        await demo.session.settled()
        let title = try #require(demo.store[card: 80].value?.card.title)
        #expect(phoneBarTitle(.asked(card: 80), store: demo.store, factory: "acme") == inALine(title))
        #expect(phoneBarTitle(.asked(card: 999), store: demo.store, factory: "acme") == "What was asked")
    }

    @Test func theEntirePreviousLaneHasAnOpaqueGround() async throws {
        let demo = try await Demo()
        for setting in [Setting.dark, .light] {
            let stage = try await Stage(
                PreviousLane(state: .idle, showsButton: true, canFind: true, isAway: false, find: {})
                    .background { Rectangle().fill(Paint.bad) },
                of: demo.session, setting)
            let button = try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label == "To your previous message" })
            let beside = CGRect(x: 0, y: button.frame.midY, width: Space.s, height: Space.s)
            #expect(try stage.picture().isOnly(.canvas, in: beside, setting.scheme))
        }
    }
}
