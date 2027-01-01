import ForgeWire
import Foundation
import Testing

@testable import ForgeDemo

struct DemoGoneTests {
    private func gone() async throws -> DemoGone {
        let data = try await DemoLink().call(.botList, Wire.encode(FactoryParams(factory: "acme")))
        let bot = try #require(Wire.decode([BotInfo].self, from: data).first { $0.id == "code-reviewer" })
        var gone = DemoGone()
        gone.add(bot)
        return gone
    }

    private func object(_ json: String) throws -> NSDictionary {
        try #require(JSONSerialization.jsonObject(with: Data(json.utf8)) as? NSDictionary)
    }

    @Test func deletingABotChangesOnlyBotListsAndOpenAssignees() async throws {
        let gone = try await gone()
        let card =
            #"{"id":"code-reviewer","column":"ready","assignee":{"bot":"code-reviewer"},"labels":["code-reviewer","bug"],"title":"code-reviewer","body":"code-reviewer","comments":[{"id":"code-reviewer","text":"code-reviewer"}]}"#
        let withoutAssignee = card.replacingOccurrences(
            of: #""assignee":{"bot":"code-reviewer"}"#, with: #""assignee":null"#)
        let done = card.replacingOccurrences(of: "ready", with: "done")
        for (method, before, after) in [
            (
                ForgeWire.Method.cardShow, #"{"card":\#(card),"description_by":{"bot":"code-reviewer"}}"#,
                #"{"card":\#(withoutAssignee),"description_by":{"bot":"code-reviewer"}}"#
            ),
            (.cardShow, #"{"card":\#(done)}"#, #"{"card":\#(done)}"#),
            (
                .boardShow, #"{"cards":[\#(card),\#(done)],"columns":[{"id":"code-reviewer"}]}"#,
                #"{"cards":[\#(withoutAssignee),\#(done)],"columns":[{"id":"code-reviewer"}]}"#
            ),
            (.channelHistory, #"{"messages":[\#(card)]}"#, #"{"messages":[\#(card)]}"#),
        ] {
            let result = try gone.without(Data(before.utf8), to: method)
            #expect(try JSONSerialization.jsonObject(with: result) as? NSDictionary == object(after))
        }
        let projects = Data(
            #"[{"name":"code-reviewer","bots":["code-reviewer","qa"],"labels":["code-reviewer"]}]"#.utf8)
        let result = try gone.without(projects, to: .projectList)
        #expect(
            try JSONSerialization.jsonObject(with: result) as? NSArray
                == JSONSerialization.jsonObject(
                    with: Data(#"[{"name":"code-reviewer","bots":["qa"],"labels":["code-reviewer"]}]"#.utf8))
                as? NSArray)
        let bots = Data(#"[{"id":"code-reviewer"},{"id":"qa"}]"#.utf8)
        #expect(
            try JSONSerialization.jsonObject(with: gone.without(bots, to: .botList)) as? NSArray
                == JSONSerialization.jsonObject(with: Data(#"[{"id":"qa"}]"#.utf8)) as? NSArray)
    }
}
