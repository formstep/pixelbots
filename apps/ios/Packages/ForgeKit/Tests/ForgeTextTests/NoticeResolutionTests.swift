import Foundation
import Testing
import ForgeWire
@testable import ForgeText

private func notice(kind: String = "mention", how: String? = nil, answers: Bool = false) throws -> MessageInfo {
    let ended = how.map { ", \"ended\": {\"kind\":\"\(kind)\",\"command\":false,\"how\":\($0)}" } ?? ""
    let approval = answers ? "\"answers\":{\"id\":7}" : "\"asks\":{\"id\":7,\"what\":\"developer mentioned you\"}"
    return try Wire.decode(MessageInfo.self, from: Data("""
        {"seq":2,"id":"notice","channel":"all","author":"forge","author_kind":"forge",
         "text":"Never infer the resolution from these words", "ts_ms":1,"approval":{\(approval)}\(ended)}
        """.utf8))
}

private func lines(_ messages: [MessageInfo], waiting: Set<Int> = []) -> [ChatLine] {
    chatLines(ChatWords(messages), runs: [], waiting: waiting, foldsRuns: false, at: Moment(Date(), calendar: Calendar(identifier: .gregorian)))
}

@Test func answeredMentionsLeaveOnlyTheOriginalBotMessage() throws {
    let original = MessageInfo(id: "original", author: "developer", authorKind: .known(.bot), text: "@you read this", tsMs: 1)
    let waiting = lines([original, try notice()], waiting: [7])
    #expect(waiting.contains { if case .asks(_, 7, "developer mentioned you") = $0 { true } else { false } })
    for answer in ["once", "deny"] {
        let how = "{\"answered\":{\"answer\":\"\(answer)\",\"edited\":false}}"
        for isAnswer in [false, true] {
            let shown = lines([original, try notice(how: how, answers: isAnswer)])
            #expect(shown.map(\.id).filter { !$0.hasPrefix("day ") } == ["original"])
        }
    }
}

@Test func unknownGoneAndOtherRetainedApprovalsAreNotMistakenForSeenMentions() throws {
    for (kind, how) in [
        ("mention", nil), ("mention", "\"expired\""), ("question", "{\"answered\":{\"answer\":\"once\",\"edited\":false}}"),
        ("permission", "{\"answered\":{\"answer\":\"deny\",\"edited\":false}}"),
        ("permission", "{\"answered\":{\"answer\":\"mac\",\"edited\":false}}"),
        ("permission", "{\"answered\":{\"answer\":\"team\",\"edited\":false}}"),
        ("permission", "{\"answered\":{\"answer\":\"once\",\"edited\":true}}"),
        ("trust", "{\"answered\":{\"answer\":\"once\",\"edited\":false}}"),
        ("done", "{\"answered\":{\"answer\":\"once\",\"edited\":false}}"),
        ("gate", "{\"answered\":{\"answer\":\"once\",\"edited\":false}}"),
        ("future", "{\"answered\":{\"answer\":\"once\",\"edited\":false}}"),
        ("mention", "{\"future\":{}}"), ("mention", "{\"answered\":{\"answer\":\"future\",\"edited\":false}}")
    ] {
        #expect(lines([try notice(kind: kind, how: how)]).contains { $0.id == "notice" }, "\(kind) \(how ?? "gone")")
    }
}

@Test func plainYesAndSupersededNoticesDoNotRemainInChat() throws {
    for kind in ["permission", "budget", "run_start"] {
        for answer in ["once", "run"] {
            let how = "{\"answered\":{\"answer\":\"\(answer)\",\"edited\":false}}"
            #expect(lines([try notice(kind: kind, how: how)]).isEmpty)
        }
    }
    #expect(lines([try notice(how: "\"superseded\"")]).isEmpty)
}
