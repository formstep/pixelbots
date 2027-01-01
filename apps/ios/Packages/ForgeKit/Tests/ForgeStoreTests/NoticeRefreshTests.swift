import Foundation
import Testing
import ForgeText
import ForgeLink
@testable import ForgeStore
@testable import ForgeWire

@MainActor @Suite(.serialized) struct NoticeRefreshTests {
    private func history(_ channel: String, _ range: ClosedRange<Int>, answer: String? = nil) -> String {
        "[" + range.map { seq in
            let ended = answer.map { ",\"ended\":{\"kind\":\"mention\",\"command\":false,\"how\":{\"answered\":{\"answer\":\"\($0)\",\"edited\":false}}}" } ?? ""
            let notice = seq == 2 ? ",\"approval\":{\"asks\":{\"id\":7,\"what\":\"developer mentioned you\"}}\(ended)" : ""
            return """
            {"seq":\(seq),"id":"m\(seq)","channel":"\(channel)","author":"\(seq == 2 ? "forge" : "developer")",
             "author_kind":"\(seq == 2 ? "forge" : "bot")","text":"Original message \(seq)","ts_ms":1\(notice)}
            """
        }.joined(separator: ",") + "]"
    }

    @Test(arguments: [Talk.lead, .project("shop"), .card(83)], ["once", "deny"])
    func aResolvedMentionRefreshesEvenOutsideTheNewestPage(_ talk: Talk, _ answer: String) async throws {
        let world = try await World.open()
        let store = try world.acme
        world.link.answer(.channelHistory, history(talk.source, 51...100))
        world.link.history(before: 51, history(talk.source, 1...50))
        store.show([.chat(talk)])
        await store.settled()
        await store.readOlder(in: talk, once: {})
        let chat = store.chat(talk)
        #expect(chat.messages.count == 100)
        #expect(chat.messages.first { $0.id == "m2" }?.ended == nil)
        world.link.history(before: 3, history(talk.source, 1...2, answer: answer))
        _ = try await world.happen("approval.resolved", "approval:7")
        #expect(chat.messages.first { $0.id == "m2" }?.ended != nil)
        let moment = Moment(Date(), calendar: Calendar(identifier: .gregorian))
        func visible() -> [String] {
            chatLines(chat.words, runs: [], waiting: [], foldsRuns: false, at: moment).map(\.id)
        }
        #expect(!visible().contains("m2"))
        #expect(visible().contains("m1"))
        #expect(chat.messages.count == 100 && chat.messages.first?.seq == 1)

        // A cached unresolved line is refreshed on reconnect, too, without
        // losing any older history or relying on replayed event data.
        chat.refreshNotices(from: try Wire.decode([MessageInfo].self, from: Data(history(talk.source, 1...2).utf8)))
        world.link.lose(.macAway)
        try await world.until { !store.isConnected }
        try await world.connect()
        #expect(!visible().contains("m2"))
        #expect(chat.messages.count == 100)

        // Reopening and paging history starts from the authoritative wire
        // resolution, with no session-only list of answered mentions.
        world.link.history(before: 51, history(talk.source, 1...50, answer: answer))
        let reopened = ChatStore(talk)
        reopened.take(newest: try Wire.decode([MessageInfo].self, from: Data(history(talk.source, 1...50, answer: answer).utf8)), limit: 50)
        #expect(!chatLines(reopened.words, runs: [], waiting: [], foldsRuns: false, at: moment).contains { $0.id == "m2" })
    }
}
