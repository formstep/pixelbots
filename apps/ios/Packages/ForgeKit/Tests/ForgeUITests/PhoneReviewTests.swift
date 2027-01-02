import ForgeText
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized) struct PhoneReview {
    @Test func donePreviewsAndFullResultsOmitTheOutsideNotice() async throws {
        let json = #"{"results":[{"card":75,"title":"Receipts","project":"shop","bot":"backend-developer","run":1,"words":"Receipts reach your mail.","tried":[],"tainted":true,"at_ms":1,"pictures":[]}],"total":1}"#
        let demo = try await Demo(link: StagedLink(answers: [.resultList: json]))
        demo.store.show([.projectResults("shop", before: nil), .card(75)])
        await demo.session.settled()
        for setting in [Setting.dark, .light] {
            let tile = try await Stage(
                PhoneProjectDone(store: demo.store, project: "shop", seen: demo.seen())
                    .padding(.horizontal, Phone.pageInset),
                of: demo.session, setting)
            let heard = try await tile.heard()
            let warning = "Written after reading something from outside. Check it before you rely on it."
            #expect(!heard.contains { $0.label.contains(warning) })
            let preview = try #require(heard.first { $0.role == "AXButton" && $0.label.contains("Receipts reach") })
            #expect(abs(preview.frame.width - setting.screen.width + 2 * Space.l) < 1)
            #expect(heard.contains {
                $0.role == "AXButton" && $0.label.hasPrefix("Receipts reach your mail.") && $0.label.hasSuffix("Opens the work")
            })
            try tile.picture().keep("review-done-outside-\(setting.name)")
            let list = try await Stage(ResultsScreen(session: demo.session, store: demo.store, project: "shop", tab: .projects), of: demo.session, setting, at: .projectResults("shop"))
            let rows = try await list.heard()
            #expect(!rows.contains { $0.label.contains(warning) })
            #expect(rows.contains { $0.role == "AXButton" && $0.label.contains("Receipts reach") })
            try list.picture().keep("review-project-results-\(setting.name)")
        }
    }

    @Test func workLinksHaveSeparateCompleteTapSquares() async throws {
        let demo = try await Demo(link: FinishedDeskLink())
        demo.store.show([.results, .card(80)])
        await demo.session.settled()
        let detail = try #require(demo.store[card: 80].value)
        let result = try #require(demo.store.shelf.results.value?.first { $0.card == 80 })
        let seen = demo.seen()
        let stage = try await Stage(PhoneWorkHead(detail: detail, seen: seen, result: result), of: demo.session)
        let heard = try await stage.heard()
        let title = try #require(heard.first { $0.label == flowing(result.words) })
        #expect(!heard.contains { $0.label == seen.moment.heading(result.atMs) })
        let links = heard.filter { $0.role == "AXButton" }
        #expect(links.contains { $0.label == "Open card #80" })
        let project = try #require(links.first { $0.label == "Project: shop" })
        let bot = try #require(links.first { $0.label == "Completed by: backend-developer" })
        for link in [project, bot] {
            #expect(link.frame.minY >= title.frame.maxY)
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

    @Test func theBotsTabKeepsWholeChoicesBelowItsHead() async throws {
        let demo = try await Demo()
        for setting in [Setting.dark, .light] {
            let at = Whereabouts()
            at.tap(.bots)
            do {
                let stage = try await Stage(FirstScreen(session: demo.session, tab: .bots), of: demo.session, setting, at)
                for selected in [false, true] {
                    let heard = try await stage.heard()
                    let choices = heard.filter {
                        $0.role == "AXButton" && ($0.label.hasPrefix("backend-developer,") || $0.label.hasPrefix("mobile,"))
                    }
                    #expect(choices.count == 2)
                    for choice in choices {
                        #expect(choice.frame.minY >= Stage.bar + Space.s, "choice \(choice.frame)")
                        #expect(abs(choice.frame.height - Phone.botChoiceHeight) < 1)
                    }
                    try stage.picture().keep("review-whole-bots-\(selected ? "selected-" : "")\(setting.name)")
                    if !selected {
                        try #require(choices.first { $0.label.hasPrefix("backend-developer,") }).press()
                        try await stage.settle()
                    }
                }
            }
            let linked = try await Stage(PhoneBots(session: demo.session, store: demo.store, bot: "designer"), of: demo.session, setting, at)
            let face = try #require(try await linked.heard().first { $0.role == "AXButton" && $0.label.hasPrefix("designer,") })
            #expect(face.isSelected)
            #expect(face.frame.minY >= Stage.bar + Space.s, "face \(face.frame)")
            #expect(face.frame.minX >= 0 && face.frame.maxX <= setting.screen.width)
            try linked.picture().keep("review-whole-linked-bot-\(setting.name)")
        }
    }

    @Test func projectChipsBeginAtThePageEdgeWithoutLosingTheirTapSquare() async throws {
        for finished in [false, true] {
            let demo = try await finished ? Demo(link: FinishedDeskLink()) : Demo()
            let number = finished ? 80 : 83
            demo.store.show([.results, .card(number)])
            await demo.session.settled()
            for setting in [Setting.dark, .light] {
                let at = Whereabouts()
                at.tap(.projects)
                let stage = try await Stage(PhoneWork(session: demo.session, store: demo.store, number: number, tab: .projects), of: demo.session, setting, at, at: .card(number))
                let project = try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label == "Project: shop" })
                #expect(project.frame.width >= Space.tap && project.frame.height >= Space.tap)
                #expect(abs(project.frame.minX - Phone.pageInset) < 1)
                let picture = try stage.picture()
                let leading = CGRect(x: Phone.pageInset, y: project.frame.minY, width: Space.xs, height: project.frame.height)
                #expect(picture.has(.panel, in: leading, setting.scheme))
                #expect(picture.has(.text, in: project.frame, setting.scheme))
                try stage.picture().keep("review-aligned-\(finished ? "finished" : "work")-\(setting.name)")
                project.press()
                #expect(at.open[.projects] == [.project("shop")])
            }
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

    @Test func thePhoneNamesResultsCardsAndFullRequests() async throws {
        let demo = try await Demo()
        demo.store.show([.card(80), .card(75), .results])
        await demo.session.settled()
        #expect(phoneBarTitle(.card(75), store: demo.store) == "Result")
        #expect(phoneBarTitle(.originalCard(75), store: demo.store) == "Card")
        #expect(phoneBarTitle(.asked(card: 80), store: demo.store) == "Details")
        #expect(phoneBarTitle(.asked(card: 999), store: demo.store) == "Details")
    }

    @Test func whatPassesBehindThePreviousLaneIsSeen() async throws {
        let demo = try await Demo()
        for setting in [Setting.dark, .light] {
            let stage = try await Stage(
                PreviousLane(state: .idle, showsButton: true, canFind: true, isAway: false, find: {})
                    .background { Rectangle().fill(Paint.bad) },
                of: demo.session, setting)
            let button = try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label == "To your previous message" })
            let beside = CGRect(x: 0, y: button.frame.midY, width: Space.s, height: Space.s)
            #expect(try stage.picture().isOnly(.bad, in: beside, setting.scheme))
        }
    }
}
