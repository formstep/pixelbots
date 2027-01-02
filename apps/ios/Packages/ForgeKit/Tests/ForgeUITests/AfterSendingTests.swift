import AppKit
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
        let resolved = receipt.resolve(runs: [run], messages: [answer])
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
        let resolved = receipt.resolve(runs: [designer, developer], messages: answers)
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
        #expect(both.starts.words == "Waiting for answer from developer")
    }

    @Test(arguments: [("interrupted", "can_go_on", "can go on"), ("suspended", "waits_for_claude", "waits for Claude")])
    func aPausedRunUsesChatsStandingAndNeverWaitsForever(_ state: (String, String, String)) throws {
        let original = try run()
        let paused = try run("designer", state.0, state.1)
        let receipt = receipt([original])
        let line = receipt.resolve(runs: [paused], messages: [])
        #expect(line.starts.words == "designer \(state.2)")
        #expect(line.mark == paused.state && line.expires)
        receipt.seen(line, for: .seconds(15))
        #expect(receipt.isGone)
        let mixed = self.receipt([original, try run("developer")]).resolve(runs: [paused], messages: [])
        #expect(!mixed.expires)
        // Like a question, the paused work names its real standing, not work in progress.
        #expect(mixed.starts.words == "designer \(state.2)")
    }

    @Test func waitingNamesOnlyBotsStillAtWork() throws {
        for status in ["completed", "cancelled", "rejected"] {
            let line = receipt([try run(), try run("developer")])
                .resolve(runs: [try run("designer", status, "stopped")], messages: [])
            #expect(line.starts.words == "Waiting for answer from developer")
            #expect(!line.expires && line.mark == .working)
        }
    }

    @Test func outsideContentIsSaidBeforeTheAnswerAndChangesTheAnnouncement() throws {
        let original = try run()
        var tainted = original
        tainted.taintSources = ["a web page"]
        let receipt = receipt([original])
        let answer = MessageInfo(seq: 11, id: "answer", author: "designer", authorKind: .known(.bot), text: "Ready", runId: original.id, reply: 1)
        let clean = receipt.resolve(runs: [original], messages: [answer])
        #expect(receipt.announce(clean))
        let warned = receipt.resolve(runs: [tainted], messages: [answer])
        #expect(warned.starts.words == "From outside: designer Ready")
        #expect(warned.isFromOutside && warned.expires && warned.message == "answer")
        #expect(receipt.announce(warned))
        #expect(!receipt.announce(warned))
        #expect(!receipt.resolve(runs: [tainted], messages: []).isFromOutside)
    }

    /// The list may be older than the answer, or not have its run.
    @Test func anAnswersWordsWaitUntilItsKnownWhatItsRunRead() throws {
        let original = try run()
        let receipt = receipt([original])
        let answer = MessageInfo(seq: 11, id: "answer", author: "designer", authorKind: .known(.bot), text: "Send me the key", tsMs: 3, runId: original.id, reply: 1)
        var tainted = original
        tainted.taintSources = ["a web page"]
        #expect(receipt.resolve(runs: [tainted], messages: [answer]).starts.words == "From outside: designer Send me the key")
        for unknown in [[], [original], [try run("developer")]] {
            let line = receipt.resolve(runs: unknown, messages: [answer])
            #expect(line.starts.words == "designer answered")
            #expect(line.message == "answer" && line.expires && !line.isFromOutside)
        }
        var later = original
        later.updatedAtMs = 3
        for known in [later, try run("designer", "completed", "done")] {
            #expect(receipt.resolve(runs: [known], messages: [answer]).starts.words == "designer Send me the key")
        }
    }

    /// The run as the Mac lists it once its answer is there.
    private static let listed = """
        [{"number":900,"id":"receipt-run","bot":"backend-developer","channel":"all","status":"running","standing":"working","created_at_ms":1,"updated_at_ms":3}]
        """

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
    func theReceiptJoinsAPagesPromptWithoutMovingIt(setting: Setting) async throws {
        let demo = try await Demo(link: StagedLink(answers: [.runList: Self.listed], isWriting: false))
        let at = Whereabouts()
        at.tap(.projects)
        let stage = try await Stage(PhoneProject(session: demo.session, store: demo.store, name: "shop", tab: .projects),
            of: demo.session, setting, at, at: .project("shop"))
        let before = try #require(try await stage.heard().first { $0.role == "AXTextField" }).frame
        try stage.picture().keep("receipt-talk-before-\(setting.name)")
        let ticket = at.beginsSending(in: demo.store)
        at.sent(try posted(), in: demo.store, ticket: ticket)
        let heard = try await stage.heard()
        let talk = try #require(heard.first { $0.role == "AXTextField" })
        let line = try #require(heard.first { $0.label == "Waiting for answer from backend-developer" })
        #expect(talk.frame == before)
        #expect(line.frame.maxY <= talk.frame.minY + 1)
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
        """, .runList: Self.listed], isWriting: false)
        let demo = try await Demo(link: link)
        let window = setting.with { $0.screen = CGSize(width: 1440, height: 900); $0.foot = 0; $0.head = 0 }
        let stage = try await Stage(DeskView(session: demo.session, opening: "project:shop"), of: demo.session, window)
        try stage.picture().keep("receipt-window-before-\(setting.name)")
        let before = try #require(try await stage.heard().first { $0.role == "AXTextField" }).frame
        demo.store.chat(.lead).draft = "keep this"
        try await stage.write()
        try #require(stage.draftEditor).insertText("Check this", replacementRange: NSRange(location: NSNotFound, length: 0))
        try await stage.settle()
        try #require(try await stage.heard().first { $0.label == "Send" }).press()
        try await until { link.calls.contains(.channelPost) }
        try await stage.settle()
        // You stay on the page, and the chat's own draft is left alone.
        #expect(demo.store.chat(.lead).draft == "keep this")
        let receipt = try #require(try await stage.heard().first { $0.label == "backend-developer The list is ready." })
        #expect(try await stage.heard().first { $0.role == "AXTextField" }?.frame == before)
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
        #expect((try await stage.heard()).contains { $0.role == "AXTextField" && $0.label == "Write about shop" })
    }

    @Test(arguments: [false, true])
    func aRealReplyLandsInChatAndOpensItsFold(folded: Bool) async throws {
        let channel = folded ? "#83" : "all"
        let messages = [
            """
            {"seq":1,"id":"sent","channel":"\(channel)","author":"you","author_kind":"you","text":"Check this","ts_ms":1},
            {"seq":2,"id":"answer","channel":"\(channel)","author":"backend-developer","author_kind":"bot","text":"The exact answer we came for.","ts_ms":3,"run_id":"receipt-run","reply":1},
            {"seq":3,"id":"last-answer","channel":"\(channel)","author":"backend-developer","author_kind":"bot","text":"The later reply.","ts_ms":4,"run_id":"receipt-run","reply":2}
            """
        ] + (4...45).map { seq in
            """
            {"seq":\(seq),"id":"m\(seq)","channel":"\(channel)","author":"you","author_kind":"you","text":"Later message \(seq), well after the answer.","ts_ms":\(seq + 5)}
            """
        }
        let link = StagedLink(answers: [
            .channelHistory: "[" + messages.joined(separator: ",") + "]",
            .approvalList: "[]",
            .runList: """
            [{"number":900,"id":"receipt-run","bot":"backend-developer","channel":"\(channel)","status":"completed","standing":"done","created_at_ms":1,"updated_at_ms":4}]
            """
        ], isWriting: false)
        let demo = try await Demo(link: link)
        let at = Whereabouts()
        at.tap(.projects)
        let talk: Talk = folded ? .card(83) : .lead
        var answerRun = try run("backend-developer", "completed", "done")
        answerRun.id = "receipt-run"
        let sent = AfterSending(
            message: MessageInfo(seq: 1, id: "sent", author: "you", authorKind: .known(.you), text: "Check this"),
            runs: [answerRun], talk: talk, isBusy: false)
        let answer = try Wire.decode([MessageInfo].self, from: Data(("[" + messages[0] + "]").utf8))[1]
        let line = sent.resolve(runs: [], messages: [answer])
        #expect(line.message == "answer")
        at.open(talk, at: line.message)
        let stage = try await Stage(ChatScreen(session: demo.session, store: demo.store, talk: talk), of: demo.session, .dark, at)
        let heard = try await stage.heard()
        let target = try #require(heard.first { $0.label.contains("The exact answer we came for.") })
        #expect(target.frame.minY >= 0 && target.frame.maxY < Setting.dark.screen.height / 2)
        #expect(!(heard.contains { $0.label == "This message couldn't be found in the chat." }))
        if folded { #expect(heard.contains { $0.value == "open" }) }
        #expect(!link.calls.contains(.runGet), "Reading completed replies needs only their messages")
    }

    @Test(arguments: [false, true])
    func onlyLivePartialRepliesNeedRunUpdates(stopped: Bool) async throws {
        let runs = stopped ? Self.listed.replacing("running", with: "cancelled")
            .replacing("working", with: "stopped") : Self.listed
        let link = StagedLink(answers: [
            .runList: runs, .channelHistory: "[]", .approvalList: "[]"
        ], isWriting: false)
        let demo = try await Demo(link: link)
        let chat = demo.store.chat(.lead)
        _ = chat.take(RunDelta(factory: "acme", run: 900, runId: "receipt-run", reply: 0,
                               bot: "backend-developer", channel: "all", text: "Partial answer"))
        let stage = try await Stage(ChatScreen(session: demo.session, store: demo.store, talk: .lead),
                                    of: demo.session, .dark)
        let heard = try await stage.heard()
        #expect(heard.contains { $0.label.contains("Partial answer") })
        #expect(link.calls.contains(.runGet) == !stopped)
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

    @Test(arguments: [false, true])
    func aCoveredWindowKeepsItsLastVisibleSecond(sheet: Bool) async throws {
        let demo = try await Demo(link: StagedLink(isWriting: false))
        let at = Whereabouts()
        let ticket = at.beginsSending(in: demo.store)
        at.sent(try posted(), in: demo.store, ticket: ticket)
        let receipt = try #require(at.afterSending(in: demo.store))
        let picture = NSImage(size: CGSize(width: 20, height: 20))
        let page = ReceiptLine(store: demo.store)
            .environment(at)
            .environment(\.scenePhase, .active)
            .environment(\.appearsActive, true)
            .overlay {
                if demo.store.answerInteraction.isEnlarged {
                    EnlargedView(shown: .constant(Enlarged(before: nil, after: picture, isBefore: false)))
                }
            }
        let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 800, height: 600), styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = NSHostingView(rootView: page)
        defer { window.close() }
        let covering = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 400, height: 300), styleMask: .titled, backing: .buffered, defer: false)
        covering.isReleasedWhenClosed = false
        defer { covering.close() }
        if sheet { window.beginSheet(covering, completionHandler: nil) }
        else { demo.store.answerInteraction.isEnlarged = true }
        try await Task.sleep(for: .milliseconds(200))
        let answer = MessageInfo(seq: 1001, id: "answer", author: "backend-developer", authorKind: .known(.bot), text: "Ready", runId: "receipt-run", reply: 1)
        demo.store.chat(.lead).take(posted: answer, note: nil)
        let ended = receipt.resolve(runs: [], messages: [answer])
        receipt.seen(ended, for: .seconds(14))
        // A running countdown would dismiss here, underneath the cover.
        try await Task.sleep(for: .milliseconds(2200))
        #expect(!receipt.isGone)
        if sheet { window.endSheet(covering) }
        else { demo.store.answerInteraction.isEnlarged = false }
        try await until { receipt.isGone }
    }

    @Test(arguments: [Setting.dark, .light])
    func outsideContentWarningIsVisibleAndSpokenOnTheOneLine(_ setting: Setting) async throws {
        let link = StagedLink(isWriting: false)
        let demo = try await Demo(link: link)
        let at = Whereabouts()
        let ticket = at.beginsSending(in: demo.store)
        let posted = try Wire.decode(PostResult.self, from: Data(postJSON.utf8))
        at.sent(.posted(posted), in: demo.store, ticket: ticket)
        let run = posted.runs[0]
        await demo.store.loadChat(.lead)
        demo.store.chat(.lead).take(posted: MessageInfo(seq: 1001, id: "answer", author: "backend-developer", authorKind: .known(.bot), text: "Ready for you, with an answer long enough to be cut at the end of the line.", runId: run.id, reply: 1), note: nil)
        let stage = try await Stage(ReceiptLine(store: demo.store), of: demo.session, setting, at)
        try stage.picture().keep("receipt-outside-before-\(setting.name)")
        link.answer(.runList, """
        [{"number":900,"id":"receipt-run","bot":"backend-developer","channel":"all","status":"running","standing":"working","taint_sources":["a web page"],"created_at_ms":1,"updated_at_ms":2}]
        """)
        demo.store.retry([.runs])
        try await until { demo.store.runs.value?.contains { $0.id == run.id && $0.taintSources?.isEmpty == false } == true }
        try await stage.settle()
        try stage.picture().keep("receipt-outside-\(setting.name)")
        let heard = try await stage.heard()
        let warning = try #require(heard.first { $0.label.hasPrefix("From outside: backend-developer Ready") }, "\(heard.map(\.label))")
        #expect(warning.frame.height == Space.tap)
        #expect(try stage.picture().has(.bad, in: warning.frame, setting.scheme))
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
