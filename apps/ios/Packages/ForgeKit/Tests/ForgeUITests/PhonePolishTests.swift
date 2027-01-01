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

    @Test func theLeadIsFirstOnceAndCanBeSelectedAndDeselected() async throws {
        let demo = try await Demo()
        let at = Whereabouts()
        at.tap(.bots)
        demo.store.chat(.lead).draft = "Keep my draft"
        let stage = try await Stage(PhoneBots(session: demo.session, store: demo.store), of: demo.session, .dark, at)
        try stage.picture().keep("bots-lead")
        let lead = try #require(demo.store.lead?.id)
        let choices = try await stage.heard().filter { $0.role == "AXButton" && ($0.label == lead || $0.label.hasPrefix("\(lead),")) }
        #expect(choices.count == 1)
        let choice = try #require(choices.first)
        #expect(choice.frame.minX == Phone.pageInset)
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
        #expect(heard.contains { $0.label == standing })
        #expect(!heard.contains { $0.label == "done" })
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
        #expect(heard.contains { $0.label == "done" })
        #expect(!heard.contains { $0.label == "Now" })
        #expect(demo.store.shelf.results.problem == nil)
        try stage.picture().keep("card-update")
        let latest = try #require(heard.first { $0.label == "Latest update" })
        let asked = try #require(heard.first { $0.label == "What was asked" })
        #expect(latest.frame.maxY <= asked.frame.minY)
        #expect(heard.contains { $0.label == "Newest update stands here." })
        try await stage.scroll()
        let rest = try await stage.heard()
        #expect(rest.contains { $0.label.contains("written by lead") })
        #expect(rest.contains { $0.label.contains(Written.warning) })
        for paragraph in request.components(separatedBy: "\n\n") {
            #expect(rest.contains { $0.label.contains(paragraph) })
        }
    }
}
