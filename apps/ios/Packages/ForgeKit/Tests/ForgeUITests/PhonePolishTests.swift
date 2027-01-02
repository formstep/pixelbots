import ForgeText
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized) struct PhonePolishTests {
    private let emptyWords = "Nothing is in progress or planned. Finished work appears here when it has a result."
    private var finishedBoard: String {
        let cards = (1...6).map {
            #"{"number":\#($0),"column":"done","title":"Finished work","priority":"normal","updated_at_ms":1}"#
        }.joined(separator: ",")
        return #"{"columns":[],"cards":[\#(cards)]}"#
    }

    @Test func quietProjectsKeepTheirDetailsAndUseTheMutedProjectsSymbol() async throws {
        let demo = try await Demo()
        let project = try #require(demo.store.quietProjects.first)
        let at = Whereabouts()
        at.tap(.projects)
        let stage = try await Stage(
            VStack(spacing: Space.m) {
                PhoneQuietProjectRow(project: project, seen: demo.seen())
                Opening(place: .project(project.name), spoken: "Reference project symbol") {
                    PhoneProjectLine(symbol: .projects, paint: .muted, name: "Reference") { EmptyView() }
                }
            }, of: demo.session, .dark, at)
        let heard = try await stage.heard()
        let row = try #require(heard.first { $0.role == "AXButton" && $0.label.hasPrefix(project.name + ",") })
        if let start = project.start { #expect(row.label.contains(start)) }
        #expect(row.label.contains(demo.seen().moment.brief(project.lastAtMs)))
        #expect(row.frame.height >= Space.tap)
        try stage.picture().keep("quiet-icon")
        let reference = try #require(heard.first { $0.label == "Reference project symbol" })
        func icon(_ frame: CGRect) -> CGRect {
            CGRect(x: frame.minX, y: frame.midY - Space.xl / 2, width: Space.xl, height: Space.xl)
        }
        let picture = try stage.picture()
        #expect(picture.pixels(icon(row.frame)) == picture.pixels(icon(reference.frame)))
        #expect(picture.has(.muted, in: icon(row.frame)))
        row.press()
        #expect(at.open[.projects] == [.project(project.name)])
    }

    @Test func aProjectWithOnlyUnpublishedDoneCardsExplainsItsEmptyContent() async throws {
        let demo = try await Demo(link: StagedLink(answers: [
            .boardShow: finishedBoard, .resultList: #"{"results":[],"total":0}"#,
        ]))
        let stage = try await Stage(PhoneProject(session: demo.session, store: demo.store, name: "shop", tab: .projects),
                                    of: demo.session, at: .project("shop"))
        await demo.session.settled()
        try stage.picture().keep("empty-project")
        #expect(demo.store[board: "shop"].value?.cards.count == 6)
        #expect(try await stage.heard().contains { $0.label == emptyWords })
    }

    @Test func anUnreadOrFailedResultListNeverClaimsTheProjectIsEmpty() async throws {
        for fails in [false, true] {
            let link = StagedLink(answers: [.boardShow: finishedBoard], held: fails ? [] : [.resultList])
            if fails { link.refuse(.resultList, "Results aren't available on this Mac.") }
            let demo = try await Demo(link: link)
            let stage = try await Stage(PhoneProject(session: demo.session, store: demo.store, name: "shop", tab: .projects),
                                        of: demo.session, at: .project("shop"))
            if fails { await demo.session.settled() }
            let heard = try await stage.heard()
            #expect(!heard.contains { $0.label == emptyWords || $0.label == "No work here yet. Ask the lead in Chat." })
            if fails { #expect(heard.contains { $0.label.contains("Results aren't available") }) }
            link.release(.resultList)
            await demo.session.settled()
        }
    }

    @Test func visibleNowOrNextContentDoesNotGetAnEmptySentence() async throws {
        let demo = try await Demo(link: StagedLink(answers: [.resultList: #"{"results":[],"total":0}"#]))
        let stage = try await Stage(PhoneProject(session: demo.session, store: demo.store, name: "shop", tab: .projects),
                                    of: demo.session, at: .project("shop"))
        await demo.session.settled()
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label == "Now" })
        #expect(!heard.contains { $0.label == emptyWords })
    }

    @Test func aVisibleResultOrFailedBoardOrDeletedProjectIsNotAnEmptyProject() async throws {
        let result = #"{"card":1,"title":"Finished work","project":"shop","bot":"lead","run":1,"words":"The finished outcome.","tried":[],"tainted":false,"at_ms":1,"pictures":[]}"#
        let link = StagedLink(answers: [.boardShow: finishedBoard, .resultList: #"{"results":[\#(result)],"total":1}"#])
        let demo = try await Demo(link: link)
        let stage = try await Stage(PhoneProject(session: demo.session, store: demo.store, name: "shop", tab: .projects),
                                    of: demo.session, at: .project("shop"))
        await demo.session.settled()
        #expect(try await stage.heard().contains { $0.label == "Done" })
        #expect(try await !stage.heard().contains { $0.label == emptyWords })
        link.answer(.resultList, #"{"results":[],"total":0}"#)
        link.refuse(.boardShow, "This project's work couldn't be read.")
        demo.store.retry([.board(project: "shop"), .projectResults("shop", before: nil)])
        await demo.session.settled()
        let failed = try await stage.heard()
        #expect(failed.contains { $0.label.contains("work couldn't be read") })
        #expect(!failed.contains { $0.label == emptyWords })
        link.answer(.projectList, "[]")
        demo.store.retry([.projects])
        await demo.session.settled()
        let gone = try await stage.heard()
        #expect(gone.contains { $0.label == "shop isn't there any more." })
        #expect(!gone.contains { $0.label == emptyWords })
    }

    @Test func idleBotsKeepNowAboveHistoryAndScopeTheMessageToTheSelection() async throws {
        let finished = #"""
            [{"number":148,"id":"148","bot":"code-reviewer","channel":"#80","status":"completed",
              "standing":"finished","created_at_ms":1798108290000,"updated_at_ms":1798108560000,
              "project":"shop","card":80,"card_title":"Refund a part of an order"}]
            """#
        let idleTeam = #"""
            [{"id":"lead","name":"lead","description":"Plan the work","face":{"shape":1,"hue":4}},
             {"id":"code-reviewer","name":"code-reviewer","description":"Review work","face":{"shape":3,"hue":5}}]
            """#
        let link = StagedLink(
            answers: [.botList: idleTeam, .runList: finished, .approvalList: "[]"], isWriting: false)
        let demo = try await Demo(link: link)
        let stage = try await Stage(PhoneBots(session: demo.session, store: demo.store), of: demo.session)
        await demo.session.settled()
        let idle = "No bots are working right now."
        let heard = try await stage.heard()
        let now = try #require(heard.first { $0.label == "Now" })
        let message = try #require(heard.first { $0.label == idle })
        let today = try #require(heard.first { $0.label == "Today" })
        #expect(now.frame.maxY <= message.frame.minY && message.frame.maxY <= today.frame.minY)
        try stage.picture().keep("bots-now-idle")
        link.hold(.runList)
        link.hold(.botList)
        demo.store.changed(.runs, isShown: true)
        demo.store.changed(.bots, isShown: true)
        #expect(try await !stage.heard().contains { $0.label == idle })
        link.release(.botList)
        #expect(try await !stage.heard().contains { $0.label == idle })
        link.release(.runList)
        await demo.session.settled()
        let refreshed = try await stage.heard()
        #expect(refreshed.contains { $0.label == idle })
        let lead = try #require(refreshed.first { $0.role == "AXButton" && $0.label.hasPrefix("lead") })
        lead.press()
        let filtered = try await stage.heard()
        #expect(filtered.contains { $0.label == "lead isn’t working right now." })
        #expect(!filtered.contains { $0.label == idle })
        link.answer(.botList, idleTeam.replacingOccurrences(of: #""id":"lead""#, with: #""id":"lead","run":152,"standing":"working""#))
        demo.store.retry([.bots])
        await demo.session.settled()
        #expect(try await !stage.heard().contains { $0.label.contains("working right now.") })
        link.answer(.botList, idleTeam)
        demo.store.retry([.bots])
        await demo.session.settled()
        link.refuse(.runList, "Unable to load runs.")
        demo.store.retry([.runs])
        await demo.session.settled()
        #expect(try await !stage.heard().contains { $0.label.contains("working right now.") })
    }

    @Test(arguments: [true, false])
    func anOldReplyCannotConfirmActivityAfterAChangeWhileHidden(_ reconnects: Bool) async throws {
        let link = StagedLink(isWriting: false)
        let demo = try await Demo(link: link)
        await demo.session.settled()
        let count = { (method: StagedLink.Method) in link.calls.filter { $0 == method }.count }
        let bots = count(.botList)
        let runs = count(.runList)
        link.hold(.botList)
        link.hold(.runList)
        demo.store.retry([.bots, .runs])
        try await until { count(.botList) > bots && count(.runList) > runs }
        if reconnects {
            demo.store.startOver(isShown: false)
        } else {
            demo.store.changed(.bots, isShown: false)
            demo.store.changed(.runs, isShown: false)
        }
        link.release(.botList)
        link.release(.runList)
        await demo.session.settled()
        demo.store.isShown()
        await demo.session.settled()
        #expect(count(.botList) == bots + 2)
        #expect(count(.runList) == runs + 2)
        #expect(demo.store.hasCurrentActivity)
    }

    @Test func theLeadIsFirstOnceAndCanBeSelectedAndDeselected() async throws {
        let demo = try await Demo()
        let at = Whereabouts()
        at.tap(.bots)
        demo.store.chat(.lead).draft = "Keep my draft"
        let stage = try await Stage(PhoneBots(session: demo.session, store: demo.store), of: demo.session, .dark, at)
        try stage.picture().keep("bots-lead")
        #expect(try await !stage.heard().contains { $0.label == "No bots are working right now." })
        let lead = try #require(demo.store.lead?.id)
        let choices = try await stage.heard().filter { $0.role == "AXButton" && ($0.label == lead || $0.label.hasPrefix("\(lead),")) }
        #expect(choices.count == 1)
        let choice = try #require(choices.first)
        #expect(choice.frame.minX == Space.l)
        choice.press()
        try await stage.settle()
        #expect(try await stage.heard().contains { ($0.label == lead || $0.label.hasPrefix("\(lead),")) && $0.isSelected })
        try #require(try await stage.heard().first { $0.role == "AXButton" && ($0.label == lead || $0.label.hasPrefix("\(lead),")) }).press()
        try await stage.settle()
        #expect(try await !stage.heard().contains { ($0.label == lead || $0.label.hasPrefix("\(lead),")) && $0.isSelected })
        #expect(demo.store.chat(.lead).draft == "Keep my draft")
        #expect(demo.store.chat(.lead).outgoing.isEmpty)
    }

    @Test func nativePauseAndPlayLabelsKeepConnectionAndOlderMacRules() async throws {
        for paused in [false, true] {
            let link = StagedLink(answers: [
                .factoryWorkState: paused ? #"{"paused_at_ms":1798105500000}"# : #"{"paused_at_ms":null}"#,
                .factoryPause: #"{"paused_at_ms":1798105500000}"#,
                .factoryResume: #"{"paused_at_ms":null}"#, .approvalList: "[]",
            ], answerMeans: .unsigned)
            let demo = try await Demo(link: link)
            let work = try #require(demo.session.shownWork)
            await work.settled()
            let stage = try await Stage(WorkMenuItem(work: work, symbol: paused ? "play.fill" : "pause.fill"), of: demo.session)
            let title = paused ? "Resume work" : "Pause all work"
            #expect(try #require(try await stage.heard().first { $0.label == title }).isOn)
            work.connection(false)
            try await stage.settle()
            let disabled = try #require(try await stage.heard().first { $0.label == title })
            #expect(!disabled.isOn)
            disabled.press()
            try await stage.settle()
            #expect(!link.calls.contains(.factoryPause) && !link.calls.contains(.factoryResume))
        }
        let link = StagedLink()
        link.refuse(.factoryWorkState, "unknown method")
        let demo = try await Demo(link: link)
        let work = try #require(demo.session.shownWork)
        await work.settled()
        let stage = try await Stage(VStack {
            Text("An older Mac")
            WorkMenuItem(work: work, symbol: "pause.fill")
        }, of: demo.session)
        #expect(try await !stage.heard().contains { $0.label == "Pause all work" || $0.label == "Resume work" })
    }

    @Test(arguments: ["future_state", "failed", "finished", "working"])
    func aDoneColumnDoesNotReplaceAnExplicitStanding(_ standing: String) async throws {
        let demo = try await Demo()
        let json = #"{"card":{"number":83,"column":"done","title":"Work title","priority":"normal","updated_at_ms":1,"standing":"\#(standing)"},"description_by":"you"}"#
        let detail = try Wire.decode(CardDetail.self, from: Data(json.utf8))
        let stage = try await Stage(PhoneWorkHead(detail: detail, seen: demo.seen()), of: demo.session)
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label == "Status: \(standing)" })
        #expect(heard.contains { $0.role == "AXButton" && $0.label == "Open card #83" })
        #expect(!heard.contains { $0.label == "Status: done" })
    }

    @Test func inactiveWorkPutsItsLatestUpdateBeforeTheOriginalRequest() async throws {
        let request = "First original paragraph.\n\nSecond original paragraph."
        let link = StagedLink(answers: [
            .cardShow: #"{"card":{"number":83,"column":"done","title":"Original title","description":"First original paragraph.\n\nSecond original paragraph.","project":"shop","priority":"normal","updated_at_ms":1},"description_by":{"bot":"lead"},"tainted":true}"#,
            .runList: "[]", .resultList: "[]",
            .channelHistory: ##"[{"seq":1,"id":"latest","channel":"#83","ts_ms":1798106400000,"author":"lead","author_kind":"bot","text":"Newest update stands here."}]"##,
        ], isWriting: false)
        let demo = try await Demo(link: link)
        let stage = try await Stage(PhoneWork(session: demo.session, store: demo.store, number: 83, tab: .projects),
                                    of: demo.session, at: .card(83))
        await demo.session.settled()
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label.contains("#83") })
        #expect(heard.contains { $0.label == "Status: done" })
        #expect(!heard.contains { $0.label == "Now" })
        #expect(demo.store.shelf.results.problem == nil)
        try stage.picture().keep("card-update")
        let latest = try #require(heard.first { $0.label == "Latest update" })
        let asked = try #require(heard.first { $0.label == "Details" })
        #expect(latest.frame.maxY <= asked.frame.minY)
        let update = try #require(heard.first { $0.label == "Newest update stands here." })
        let time = demo.seen().moment.when(1798106400000)
        let byline = try #require(heard.first { $0.label.contains("lead") && $0.label.contains(time) })
        #expect(latest.frame.maxY <= byline.frame.minY)
        #expect(byline.frame.maxY <= update.frame.minY)
        try await stage.scroll()
        let rest = try await stage.heard()
        #expect(rest.contains { $0.label.contains("written by lead") })
        #expect(!rest.contains { $0.label.contains("content from outside") })
        for paragraph in request.components(separatedBy: "\n\n") {
            #expect(rest.contains { $0.label.contains(paragraph) })
        }
    }
}
