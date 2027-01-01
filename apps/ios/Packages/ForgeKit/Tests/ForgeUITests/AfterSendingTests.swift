import ForgeText
import ForgeWire
import Foundation
import SwiftUI
import Testing
@testable import ForgeStore
@testable import ForgeUI

@MainActor @Suite(.serialized)
struct AfterSendingTests {
    private func run(_ bot: String = "designer", _ status: String = "running", _ standing: String = "working") throws -> RunSummary {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try decoder.decode(RunSummary.self, from: Data("""
        {"number":1,"id":"\(bot)-run","bot":"\(bot)","channel":"all","status":"\(status)","standing":"\(standing)","created_at_ms":1,"updated_at_ms":2}
        """.utf8))
    }

    private func receipt(_ runs: [RunSummary], busy: Bool = false) -> AfterSending {
        AfterSending(message: MessageInfo(seq: 10, id: "mine", channel: "all", author: "you", authorKind: .known(.you), text: "Check this"), runs: runs, talk: .lead, isBusy: busy)
    }

    @Test func waitingBusyAnswerAndDestination() throws {
        let run = try run()
        let receipt = receipt([run])
        let waiting = receipt.resolve(runs: [], messages: [])
        #expect(waiting.starts.words == "Waiting for answer from designer")
        #expect(waiting.message == "mine" && waiting.mark == .working && !waiting.expires)
        #expect(self.receipt([try self.run("designer", "queued", "queued")], busy: true).resolve(runs: [], messages: []).starts.words == "designer answers when its run ends")
        let answer = MessageInfo(seq: 11, id: "answer", author: "designer", authorKind: .known(.bot), text: "**Ready**. [See it](https://example.com)", runId: run.id)
        let resolved = receipt.resolve(runs: [], messages: [answer])
        #expect(resolved.starts.words == "designer Ready. See it")
        #expect(resolved.message == "answer" && resolved.mark == nil && resolved.expires)
        let whereabouts = Whereabouts()
        whereabouts.tap(.projects)
        whereabouts.push(.project("shop"))
        whereabouts.open(receipt.talk, at: resolved.message)
        #expect(whereabouts.open[.projects] == [.project("shop"), .conversation(.lead)])
        #expect(whereabouts.messageOpening?.id == "answer")
        whereabouts.open[.projects]?.removeLast()
        #expect(whereabouts.open[.projects] == [.project("shop")])
    }

    @Test func needsYouStuckAndSeveralBots() throws {
        let designer = try run()
        let developer = try run("developer")
        let receipt = receipt([designer, developer])
        #expect(receipt.resolve(runs: [], messages: []).starts.words == "Waiting for answers from designer and developer")
        let needs = receipt.resolve(runs: [try run("designer", "waiting", "asks_you")], messages: [])
        #expect(needs.starts.words == "designer needs you" && needs.mark == .asksYou)
        #expect(needs.message == "mine" && !needs.expires)
        let stuck = self.receipt([designer]).resolve(runs: [try run("designer", "failed", "failed")], messages: [])
        #expect(stuck.starts.words == "designer got stuck" && stuck.mark == .failed && stuck.expires)
        let answers = [
            MessageInfo(seq: 11, id: "first", author: "designer", authorKind: .known(.bot), text: "First", runId: designer.id),
            MessageInfo(seq: 12, id: "newest", author: "developer", authorKind: .known(.bot), text: "Newest", runId: developer.id),
            MessageInfo(seq: 13, id: "other", author: "developer", authorKind: .known(.bot), text: "Unrelated", runId: "other-run"),
        ]
        let resolved = receipt.resolve(runs: [], messages: answers)
        #expect(resolved.starts.words == "developer Newest" && resolved.message == "newest" && resolved.expires)
        #expect(!receipt.resolve(runs: [], messages: [answers[0]]).expires)
    }

    @Test func aRunThatEndsWithoutAnAnswerIsNotWaitedFor() throws {
        let designer = try run()
        let receipt = receipt([designer])
        let silent = receipt.resolve(runs: [try run("designer", "completed", "done")], messages: [])
        #expect(silent.starts.words == "designer finished without an answer")
        #expect(silent.mark == nil && silent.message == "mine" && silent.expires)
        for status in ["cancelled", "rejected"] {
            let stopped = receipt.resolve(runs: [try run("designer", status, "stopped")], messages: [])
            #expect(stopped.starts.words == "designer was stopped" && stopped.expires)
        }
        // Its answer may be read a moment after its end, and another may still work.
        let answer = MessageInfo(seq: 11, id: "answer", author: "designer", authorKind: .known(.bot), text: "Ready", runId: designer.id)
        #expect(receipt.resolve(runs: [try run("designer", "completed", "done")], messages: [answer]).message == "answer")
        let both = self.receipt([designer, try run("developer")])
            .resolve(runs: [try run("designer", "completed", "done")], messages: [])
        #expect(both.mark == .working && !both.expires)
    }

    private var postJSON: String {
        """
        {"message":{"seq":1000,"id":"mine","channel":"all","author":"you","author_kind":"you","text":"Check this","ts_ms":1},
         "runs":[{"number":900,"id":"receipt-run","bot":"backend-developer","channel":"all","status":"running","standing":"working","created_at_ms":1,"updated_at_ms":2}]}
        """
    }

    private func posted(_ id: String = "mine") throws -> Sent {
        .posted(try Wire.decode(PostResult.self, from: Data(postJSON.replacing("mine", with: id).utf8)))
    }

    @Test func sendingInChatCreatesTheWindowReceipt() async throws {
        let demo = try await Demo(link: StagedLink(isWriting: false))
        let at = Whereabouts()
        at.questions(in: demo.store).later()
        demo.store.chat(.lead).draft = "@backend-developer Check this"
        let stage = try await Stage(ChatScreen(session: demo.session, store: demo.store, talk: .lead), of: demo.session, .dark, at)
        try #require(try await stage.heard().first { $0.label == "Send" }).press()
        try await until { at.afterSending(in: demo.store) != nil }
        #expect(at.afterSending(in: demo.store)?.talk == .lead)
        #expect(!(try await stage.heard()).contains { $0.label.hasPrefix("Waiting for answer") })
    }

    @Test func theLatestSendWinsAndLeavingAPageDoesNotDismissIt() async throws {
        let demo = try await Demo()
        let at = Whereabouts()
        let old = at.beginsSending(in: demo.store)
        let new = at.beginsSending(in: demo.store)
        at.sent(try posted("new"), in: demo.store, ticket: new)
        at.sent(try posted("old"), in: demo.store, ticket: old)
        #expect(at.afterSending(in: demo.store)?.message.id == "new")
        at.tap(.projects)
        at.push(.project("shop"))
        at.tap(.bots)
        #expect(at.afterSending(in: demo.store)?.message.id == "new")
        _ = at.beginsSending(in: demo.store)
        #expect(at.afterSending(in: demo.store) == nil)
    }

    @Test(arguments: [Setting.dark, .light])
    func pagesShowASolidReceiptAndChatDoesNot(setting: Setting) async throws {
        let demo = try await Demo()
        let at = Whereabouts()
        at.tap(.projects)
        let stage = try await Stage(FirstScreen(session: demo.session, tab: .projects), of: demo.session, setting, at)
        try stage.picture().keep("receipt-projects-before-\(setting.name)")
        let ticket = at.beginsSending(in: demo.store)
        at.sent(try posted(), in: demo.store, ticket: ticket)
        try await stage.settle()
        let receipt = try #require(try await stage.heard().first { $0.label == "Waiting for answer from backend-developer" })
        #expect(receipt.frame.height >= Space.tap)
        #expect(try stage.picture().has(.panel, setting.scheme))
        try stage.picture().keep("receipt-projects-after-\(setting.name)")
        receipt.press()
        #expect(at.messageOpening?.id == "mine")
        #expect(at.open[.projects]?.last == .conversation(.lead))
        #expect(at.afterSending(in: demo.store) == nil)
        let chat = try await Stage(ChatScreen(session: demo.session, store: demo.store, talk: .lead), of: demo.session, setting, at)
        #expect(!(try await chat.heard()).contains { $0.label.hasPrefix("Waiting for answer") })
    }

    @Test(arguments: [Setting.dark, .light])
    func tabJoinsTalkWithoutMovingIt(setting: Setting) async throws {
        let demo = try await Demo()
        let at = Whereabouts()
        at.tap(.projects)
        let stage = try await Stage(PhoneProject(session: demo.session, store: demo.store, name: "shop", tab: .projects),
            of: demo.session, setting, at, at: .project("shop"))
        let before = try #require(try await stage.heard().first { $0.label == "Talk about shop" }).frame
        try stage.picture().keep("receipt-talk-before-\(setting.name)")
        let ticket = at.beginsSending(in: demo.store)
        at.sent(try posted(), in: demo.store, ticket: ticket)
        let heard = try await stage.heard()
        let talk = try #require(heard.first { $0.label == "Talk about shop" })
        let line = try #require(heard.first { $0.label == "Waiting for answer from backend-developer" })
        #expect(talk.frame == before)
        #expect(abs(line.frame.maxY - talk.frame.minY) < 1)
        #expect(line.frame.height >= Space.tap)
        try stage.picture().keep("receipt-talk-after-\(setting.name)")
        demo.store.chat(.lead).take(posted: MessageInfo(seq: 1001, id: "answer", channel: "all", author: "backend-developer", authorKind: .known(.bot), text: "**The list is ready.** There is room for a long answer here.", tsMs: 3, runId: "receipt-run"), note: nil)
        try await stage.settle()
        try stage.picture().keep("receipt-talk-answer-\(setting.name)")
        let answer = try #require(try await stage.heard().first { $0.label.hasPrefix("backend-developer The list is ready.") })
        answer.press()
        #expect(at.messageOpening?.id == "answer")
    }

    @Test(arguments: [Setting.dark, .light])
    func macWindowSendNavigateAndBack(setting: Setting) async throws {
        let link = StagedLink(answers: [.channelPost: postJSON, .channelHistory: """
        [{"seq":1000,"id":"mine","channel":"all","author":"you","author_kind":"you","text":"Check this","ts_ms":1},
         {"seq":1001,"id":"receipt-answer","channel":"all","author":"backend-developer","author_kind":"bot","text":"The list is ready.","ts_ms":3,"run_id":"receipt-run"}]
        """], isWriting: false)
        let demo = try await Demo(link: link)
        let window = setting.with { $0.screen = CGSize(width: 1440, height: 900); $0.foot = 0; $0.head = 0 }
        let stage = try await Stage(DeskView(session: demo.session, opening: "project:shop"), of: demo.session, window)
        try stage.picture().keep("receipt-window-before-\(setting.name)")
        let talkBefore = try #require(try await stage.heard().first { $0.label == "Talk about shop" })
        talkBefore.press()
        try await stage.settle()
        demo.store.chat(.lead).draft = "Check this"
        try #require(try await stage.heard().first { $0.label == "Send" }).press()
        try await until { link.calls.contains(.channelPost) }
        try await stage.settle()
        try #require(try await stage.heard().first { $0.role == "AXButton" && $0.label == "shop" }).press()
        try await stage.settle()
        let receipt = try #require(try await stage.heard().first { $0.label == "backend-developer The list is ready." })
        let talkAfter = try #require(try await stage.heard().first { $0.label == "Talk about shop" })
        #expect(talkAfter.frame == talkBefore.frame)
        #expect(receipt.frame.minY > window.screen.height / 2)
        #expect(receipt.frame.height >= Space.tap)
        #expect(receipt.frame.width < Desk.page)
        try stage.picture().keep("receipt-window-after-\(setting.name)")
        receipt.press()
        try await stage.settle()
        #expect((try await stage.heard()).contains { $0.label.contains("The list is ready.") })
        #expect(!(try await stage.heard()).contains { $0.label == "backend-developer The list is ready." })
        let back = try #require(try await stage.heard().first { $0.label == "shop" && $0.frame.minX >= Desk.sidebar.ideal && $0.frame.minY < Space.tap })
        back.press()
        try await stage.settle()
        #expect((try await stage.heard()).contains { $0.label == "Talk about shop" })
    }

    @Test func aReceiptFindsItsExactMessageNotTheNearestOneOfYours() async throws {
        let link = HistoryLink(total: 200, yours: [120, 177])
        let demo = try await Demo(link: link)
        await demo.store.loadChat(.lead)
        let previous = PreviousMessage()
        previous.find(message: "m110", in: demo.store, talk: .lead, once: {})
        await previous.settled()
        #expect(previous.destination == "m110")
        previous.cancel()
        previous.find(message: "gone", in: demo.store, talk: .lead, once: {})
        await previous.settled()
        #expect(previous.destination == nil)
        #expect(previous.state == .failed("This message couldn't be found in the chat."))
    }

    @Test func lifetimeCountsOnlyVisibleSettledTimeAndAnnouncesOnce() throws {
        let receipt = receipt([try run()])
        let waiting = receipt.resolve(runs: [], messages: [])
        receipt.seen(waiting, for: .seconds(100))
        #expect(!receipt.isGone)
        let ended = receipt.resolve(runs: [try run("designer", "failed", "failed")], messages: [])
        #expect(receipt.announce(ended))
        #expect(!receipt.announce(ended))
        receipt.seen(ended, for: .seconds(8))
        #expect(!receipt.isGone)
        // No call while off-screen: navigation/background time doesn't count.
        receipt.seen(ended, for: .seconds(6))
        #expect(!receipt.isGone)
        receipt.seen(ended, for: .seconds(1))
        #expect(receipt.isGone)
    }
}
