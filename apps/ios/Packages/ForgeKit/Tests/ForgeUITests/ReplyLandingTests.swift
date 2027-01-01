import ForgeText
import Foundation
import Testing
@testable import ForgeStore
@testable import ForgeUI
@testable import ForgeWire

@MainActor struct ReplyLandingTests {
    @Test(arguments: [false, true])
    func aPendingExactJumpFindsItsRowAgainWhenCompletionFoldsIt(_ desk: Bool) async throws {
        let demo = try await Demo(link: StagedLink(isWriting: false))
        let talk = Talk.card(83)
        let chat = demo.store.chat(talk)
        let a = MessageInfo(seq: 1, id: "A", author: "developer", authorKind: .known(.bot), text: "A", runId: "r", reply: 0)
        let b = MessageInfo(seq: 2, id: "B", author: "developer", authorKind: .known(.bot), text: "B", runId: "r", reply: 1)
        chat.take(newest: [a, b], limit: 50)
        var run = RunSummary(number: 1, bot: "developer", channel: "#83", status: .known(.running), standing: .known(.working), createdAtMs: 1, updatedAtMs: 2)
        run.id = "r"
        let moment = Moment(Date(), calendar: Calendar(identifier: .gregorian))
        func lines() -> [ChatLine] {
            chatLines(chat.words, runs: [run], waiting: [], foldsRuns: true, at: moment)
        }
        let previous = PreviousMessage()
        var opened: Set<String> = []
        var requested: [String] = []
        previous.laysOut(ChatOrder(rows: lines().map(\.id), yours: []))
        previous.find(message: "A", in: demo.store, talk: talk, showing: { message in
            requested.append(message.id)
            let landing = ReplyLanding(message: message, lines: lines())
            if landing.opensFold { opened.insert(landing.row) }
            return landing.row
        }, once: {})
        #expect(previous.ready == "r/0")
        let scroll = ChatScroll()
        previous.goes(in: scroll, isReadable: true)
        run.status = .known(.completed)
        previous.laysOut(ChatOrder(rows: lines().map(\.id), yours: []))
        #expect(previous.destination == "r/1", "\(desk ? "Mac" : "phone"): A's row no longer exists")
        #expect(previous.ready == "r/1" && opened == ["r/1"])
        #expect(requested == ["A", "A"], "always resolve the original request, never the previous row")
        previous.goes(in: scroll, isReadable: true)
        previous.lands(on: "r/1")
        previous.laysOut(ChatOrder(rows: ["new row"], yours: []))
        #expect(previous.destination == nil && requested.count == 2, "landing releases the target")

        run.status = .known(.running)
        previous.find(message: "A", in: demo.store, talk: talk, showing: { $0.replyId }, once: {})
        previous.cancel() // A reader's scroll takes over through ChatBrowsing.
        run.status = .known(.completed)
        previous.laysOut(ChatOrder(rows: lines().map(\.id), yours: []))
        #expect(previous.destination == nil)
    }
}
