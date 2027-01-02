import ForgeText
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized) struct PhoneResults {
    @Test func fadesAppearOnlyWhereContentContinuesPastTheScreen() {
        let fits = StripEdges(start: 0, end: 390, width: 390)
        #expect(!fits.before && !fits.after)
        let first = StripEdges(start: 0, end: 390, width: 900)
        #expect(!first.before && first.after)
        let middle = StripEdges(start: 240, end: 630, width: 900)
        #expect(middle.before && middle.after)
        let last = StripEdges(start: 510, end: 900, width: 900)
        #expect(last.before && !last.after)
        let paddingOnly = StripEdges(start: 8, end: 398, width: 410)
        #expect(!paddingOnly.before && !paddingOnly.after)
    }

    @Test func doneTilesOpenTheWorkWithoutARedundantAllLink() async throws {
        let demo = try await Demo(link: FinishedDeskLink())
        demo.store.show([.results, .projectResults("shop", before: nil), .card(80), .card(97), .card(75)])
        await demo.session.settled()
        let whereAt = Whereabouts()
        whereAt.tap(.projects)
        for setting in [Setting.dark, .light] {
            let stage = try await Stage(
                PhoneProjectDone(store: demo.store, project: "shop", seen: demo.seen())
                    .padding(.horizontal, Phone.pageInset),
                of: demo.session, setting, whereAt)
            let heard = try await stage.heard()
            let tile = try #require(heard.first { $0.role == "AXButton" && $0.label.contains("You can now refund") })
            let card = try #require(heard.first { $0.role == "AXButton" && $0.label == "Open card #80" })
            #expect(card.frame.width >= Space.tap && card.frame.height >= Space.tap)
            #expect(tile.frame.contains(CGPoint(x: card.frame.midX, y: card.frame.midY)))
            #expect(abs(tile.frame.width - Phone.resultWidth(in: setting.screen.width, single: false)) < 1)
            #expect(abs(tile.frame.minX - Space.l) < 1)
            #expect(tile.frame.width > setting.screen.width * 0.7)
            #expect(tile.frame.maxX + Space.m + Space.xxl < setting.screen.width)
            try stage.picture().keep("done-strip-\(setting.name)")
            card.press()
            #expect(whereAt.open[.projects]?.last == .originalCard(80))
            tile.press()
            #expect(whereAt.open[.projects]?.last == .card(80))
            #expect(!heard.contains { $0.label == "After, open picture" })
            #expect(!heard.contains { $0.label.hasPrefix("All ") }, "all three results are in the preview")
            #expect(whereAt.open[.projects]?.last == .card(80))
            #expect(PhoneResultList.project("checkout", in: demo.store).isEmpty)
        }
    }

    @Test func allResultsShowTheNumberOfTheWorkTheyOpen() async throws {
        let demo = try await Demo(link: FinishedDeskLink())
        demo.store.show([.projectResults("shop", before: nil)])
        await demo.session.settled()
        let at = Whereabouts()
        at.tap(.projects)
        let stage = try await Stage(
            ResultsScreen(session: demo.session, store: demo.store, project: "shop", tab: .projects),
            of: demo.session, .dark, at, at: .projectResults("shop"))
        let heard = try await stage.heard()
        let result = try #require(heard.first { $0.role == "AXButton" && $0.label.contains("You can now refund") })
        let number = try #require(heard.first { $0.role == "AXButton" && $0.label == "Open card #80" })
        #expect(result.frame.contains(CGPoint(x: number.frame.midX, y: number.frame.midY)))
        let picture = try stage.picture()
        let look = try #require(demo.store.looks["backend-developer"])
        #expect(picture.hasFace(look.hue, in: result.frame))
        try picture.keep("phone-all-results-dark")
        number.press()
        #expect(at.open[.projects]?.last == .originalCard(80))
        result.press()
        #expect(at.open[.projects]?.last == .card(80))
    }

    @Test func projectShowsDoneWithoutFiles() async throws {
        let demo = try await Demo()
        demo.store.show([.results, .card(75), .card(80), .card(97)])
        await demo.session.settled()
        let whereAt = Whereabouts()
        whereAt.tap(.projects)
        for setting in [Setting.dark, .light] {
            let stage = try await Stage(PhoneProject(session: demo.session, store: demo.store, name: "shop", tab: .projects), of: demo.session, setting, whereAt, at: .project("shop"))
            let heard = try await stage.heard()
            #expect(heard.contains { $0.label == "Done" })
            let number = try #require(heard.first { $0.role == "AXButton" && $0.label == "Open card #75" })
            number.press()
            #expect(whereAt.open[.projects]?.last == .originalCard(75))
            #expect(!heard.contains { $0.label == "Files" })
            try stage.picture().keep("phone-project-results-\(setting.name)")
        }
    }

    @Test func aPagedProjectNeverClaimsItsFirstPageIsComplete() async throws {
        let result = #"{"card":80,"title":"Refunds","project":"shop","bot":"developer","run":1,"words":"Refunds work.","tried":[],"tainted":false,"at_ms":1,"pictures":[]}"#
        let json = #"{"results":[\#(result)],"total":201,"next":{"at_ms":1,"card":80}}"#
        let demo = try await Demo(link: StagedLink(answers: [.resultList: json]))
        demo.store.show([.projectResults("shop", before: nil)])
        await demo.session.settled()
        #expect(!PhoneResultList.isComplete("shop", in: demo.store))
        #expect(demo.store.shelf[results: "shop", before: nil].value?.total == 201)
    }

    @Test func aFailedReadNeverLooksLikeAnEmptyProject() async throws {
        let link = StagedLink()
        link.refuse(.resultList, "This Mac can't supply results.")
        let demo = try await Demo(link: link)
        let stage = try await Stage(ResultsScreen(session: demo.session, store: demo.store, project: "shop", tab: .projects), of: demo.session)
        await demo.session.settled()
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label.contains("This Mac can't supply results.") })
        #expect(!heard.contains { $0.label.contains("When a bot finishes") })
    }

    @Test func unacceptedWorkNeverBecomesDone() async throws {
        let demo = try await Demo()
        demo.store.show([.results, .projectResults("shop", before: nil), .card(80), .card(97), .card(75)])
        await demo.session.settled()
        #expect(!PhoneResultList.project("shop", in: demo.store).contains { $0.card == 80 })
        let stage = try await Stage(PhoneWork(session: demo.session, store: demo.store, number: 80, tab: .chats), of: demo.session, at: .card(80))
        #expect(try await !stage.heard().contains { $0.label == "What was tried" })
    }

    @Test func finishedWorkShowsResultPicturesTriedAndOriginalAttribution() async throws {
        let demo = try await Demo(link: FinishedDeskLink())
        demo.store.show([.results, .card(80)])
        await demo.session.settled()
        for setting in [Setting.dark, .light] {
            let stage = try await Stage(
                PhoneWork(session: demo.session, store: demo.store, number: 80, tab: .projects),
                of: demo.session, setting, at: .card(80))
            let heard = try await stage.heard()
            #expect(heard.contains { $0.label.contains("You can now refund single things") })
            #expect(heard.contains { $0.role == "AXButton" && $0.label == "Open card #80" })
            #expect(heard.contains { $0.label == "What was tried" })
            #expect(heard.contains { $0.label == "Details" })
            #expect(heard.contains { $0.label == "Before, open picture" })
            #expect(heard.contains { $0.label == "After, open picture" })
            #expect(!heard.contains { $0.label == "Stop" })
            try stage.picture().keep("phone-finished-\(setting.name)")
        }
    }

    @Test func numberOnFinishedWorkOpensTheOriginalCardInTheSameTab() async throws {
        let demo = try await Demo(link: FinishedDeskLink())
        demo.store.show([.results, .card(80)])
        await demo.session.settled()
        let at = Whereabouts()
        at.tap(.projects)
        at.push(.card(80))
        let result = try await Stage(
            PushedScreen(session: demo.session, place: .card(80), tab: .projects),
            of: demo.session, .dark, at, at: .card(80))
        let links = try await result.heard()
        try #require(links.first { $0.role == "AXButton" && $0.label == "Open card #80" }).press()
        #expect(at.open[.projects] == [.card(80), .originalCard(80)])
        let original = try await Stage(
            PushedScreen(session: demo.session, place: .originalCard(80), tab: .projects),
            of: demo.session, .dark, at, at: .originalCard(80))
        let heard = try await original.heard()
        #expect(heard.contains { $0.label.hasPrefix("Refund a part of an order") })
        #expect(heard.contains { $0.label == "Details" })
        #expect(!heard.contains { $0.label == "What was tried" || $0.label == "Open card #80" })
        try original.picture().keep("phone-original-card-dark")
    }

    @Test func picturePagingAndClosingPreserveTheDraftAndQuestion() async throws {
        let demo = try await Demo(link: FinishedDeskLink())
        demo.store.show([.results, .card(80)])
        await demo.session.settled()
        let result = try #require(demo.store.shelf.results.value?.first { $0.card == 80 })
        let whereAt = Whereabouts()
        whereAt.ask = 41
        demo.store.chat(.lead).draft = "Keep the receipt"
        var closed = false
        let stage = try await Stage(
            PhonePictureViewer(store: demo.store, result: result, initial: .before) { closed = true },
            of: demo.session, .dark, whereAt)
        await demo.session.settled()
        for side in PictureSide.allCases {
            #expect(demo.store.shelf[picture: ResultPictureParams(factory: demo.store.id, card: result.card, side: side)].value != nil)
        }
        let heard = try await stage.heard()
        try stage.picture().keep("phone-picture-before-dark")
        let before = try #require(heard.first { $0.role == "AXSlider" && $0.label == "Before" && $0.value == "0" })
        before.increment()
        try await stage.settle()
        await demo.session.settled()
        try await stage.settle()
        #expect(try await stage.heard().contains { $0.role == "AXSlider" && $0.label == "After" && $0.value == "1" })
        try stage.picture().keep("phone-picture-after-dark")
        try #require(try await stage.heard().first { $0.label == "Close" && $0.role == "AXButton" }).press()
        #expect(closed)
        #expect(whereAt.ask == 41)
        #expect(demo.store.chat(.lead).draft == "Keep the receipt")
    }
}
