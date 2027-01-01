import ForgeDemo
import ForgeWire
import SwiftUI
import Testing

@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized) struct FactoryPauseTests {
    private static let paused = #"{"paused_at_ms":1798105500000}"#
    private static let running = #"{"paused_at_ms":null}"#

    private func demo(paused: Bool = true) async throws -> (Demo, StagedLink) {
        let link = StagedLink(answers: [
            .factoryWorkState: paused ? Self.paused : Self.running,
            .factoryPause: Self.paused, .factoryResume: Self.running,
            .approvalList: "[]"
        ], answerMeans: .unsigned)
        let demo = try await Demo(link: link)
        await demo.session.shownWork?.settled()
        return (demo, link)
    }

    @Test func theSharedMenuItemPausesAndResumesWithoutAQuestion() async throws {
        let (demo, link) = try await demo(paused: false)
        let work = try #require(demo.session.shownWork)
        let stage = try await Stage(WorkMenuItem(work: work), of: demo.session)
        let pause = try #require(try await stage.heard().first { $0.label == "Pause all work" })
        pause.press()
        try await until { work.isPaused }
        try await stage.settle()
        #expect(link.calls.filter { $0 == .factoryPause }.count == 1)
        let resume = try #require(try await stage.heard().first { $0.label == "Resume work" })
        resume.press()
        try await until { !work.isPaused }
        #expect(link.calls.filter { $0 == .factoryResume }.count == 1)
    }

    @Test(arguments: [false, true], [false, true])
    func theNoticeStandsAboveThePromptAndResumeDoesNotLoseItsDraft(_ desk: Bool, _ light: Bool) async throws {
        let (demo, link) = try await demo()
        demo.store.chat(.lead).draft = "keep these words"
        let setting = Setting(name: light ? "light" : "dark", scheme: light ? .light : .dark,
                              screen: desk ? CGSize(width: 1_180, height: 900) : CGSize(width: 402, height: 874),
                              foot: desk ? 0 : 34, head: desk ? 0 : Stage.statusBar)
        let stage = try await Stage(
            Group {
                if desk { DeskView(session: demo.session) }
                else {
                    ChatScreen(session: demo.session, store: demo.store, talk: .lead)
                        .environment(\.factoryWorkSession, demo.session)
                }
            }, of: demo.session, setting)
        let heard = try await stage.heard()
        let line = try #require(heard.first { $0.label.hasPrefix("Paused since ") })
        let resume = try #require(heard.first { $0.role == "AXButton" && $0.label == "Resume" })
        let draft = try #require(heard.first { $0.role == "AXTextField" && $0.value == "keep these words" })
        #expect(line.frame.maxY <= draft.frame.minY)
        let spoken = try await stage.heardInTurn()
        let lineIndex = try #require(spoken.firstIndex { $0.label == line.label })
        let buttonIndex = try #require(spoken.firstIndex { $0.label == "Resume" })
        #expect(lineIndex < buttonIndex)
        if !desk { #expect(resume.frame.height >= Space.tap && resume.frame.width >= Space.tap) }
        let picture = "factory-\(desk ? "mac" : "phone")-\(setting.name)"
        try stage.picture().keep("\(picture)-paused")
        resume.press()
        try await until { demo.session.shownWork?.isPaused == false }
        try await stage.settle()
        #expect(demo.store.chat(.lead).draft == "keep these words")
        #expect(link.calls.filter { $0 == .factoryResume }.count == 1)
        #expect(try await !stage.heard().contains { $0.label.hasPrefix("Paused since ") })
        try stage.picture().keep("\(picture)-resumed")
    }

    @Test func theNoticeStaysAboveAnAnswerableQuestion() async throws {
        let (demo, link) = try await demo()
        link.answer(.approvalList, #"[{"id":3,"requested_by":"qa","created_at_ms":95460000,"ask":{"kind":"question","about":"which","question":"Which?","choices":["Red","Blue"]}}]"#)
        demo.store.retry([.asks])
        await demo.store.settled()
        let stage = try await Stage(
            ChatScreen(session: demo.session, store: demo.store, talk: .lead)
                .environment(\.factoryWorkSession, demo.session).environment(\.isDesk, true),
            of: demo.session)
        try await Task.sleep(for: Desk.rest * 2)
        try await stage.scroll(listAt: 1)
        let heard = try await stage.heard()
        let line = try #require(heard.first { $0.label.hasPrefix("Paused since ") })
        let later = try #require(heard.first { $0.label == "Later" })
        #expect(line.frame.maxY <= later.frame.minY)
        #expect(heard.contains { $0.label == "Resume" })
        #expect(try #require(heard.first { $0.role == "AXButton" && $0.label == "Red" }).isOn)
        try stage.picture().keep("factory-paused-question")
    }

    @Test func aLostConnectionKeepsTheNoticeButDisablesResume() async throws {
        let (demo, _) = try await demo()
        demo.session.shownWork?.connection(false)
        let stage = try await Stage(WorkPauseLine().environment(\.factoryWorkSession, demo.session), of: demo.session)
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label.hasPrefix("Paused since ") })
        #expect(try #require(heard.first { $0.label == "Resume" }).isOn == false)
    }

    @Test func anOlderMacHasNoMenuItemOrPauseNotice() async throws {
        let link = StagedLink()
        link.refuse(.factoryWorkState, "unknown method")
        let demo = try await Demo(link: link)
        await demo.session.shownWork?.settled()
        let work = try #require(demo.session.shownWork)
        #expect(!work.isAvailable)
        let stage = try await Stage(VStack {
            Text("An older Mac")
            WorkMenuItem(work: work)
            WorkPauseLine()
        }.environment(\.factoryWorkSession, demo.session), of: demo.session)
        #expect(try await !stage.heard().contains { $0.label.contains("Pause") || $0.label.contains("Resume") })
    }
}
