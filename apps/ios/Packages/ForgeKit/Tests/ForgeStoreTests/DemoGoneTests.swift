import ForgeWire
import Foundation
import Testing

@testable import ForgeDemo

struct DemoGoneTests {
    private func gone() async throws -> DemoGone {
        let data = try await DemoLink().call(.botList, Wire.encode(FactoryParams(factory: "acme")))
        let bot = try #require(Wire.decode([BotInfo].self, from: data).first { $0.id == "reviewer" })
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
            #"{"id":"reviewer","column":"ready","assignee":{"bot":"reviewer"},"labels":["reviewer","bug"],"title":"reviewer","body":"reviewer","comments":[{"id":"reviewer","text":"reviewer"}]}"#
        let withoutAssignee = card.replacingOccurrences(
            of: #""assignee":{"bot":"reviewer"}"#, with: #""assignee":null"#)
        let done = card.replacingOccurrences(of: "ready", with: "done")
        for (method, before, after) in [
            (
                ForgeWire.Method.cardShow, #"{"card":\#(card),"description_by":{"bot":"reviewer"}}"#,
                #"{"card":\#(withoutAssignee),"description_by":{"bot":"reviewer"}}"#
            ),
            (.cardShow, #"{"card":\#(done)}"#, #"{"card":\#(done)}"#),
            (
                .boardShow, #"{"cards":[\#(card),\#(done)],"columns":[{"id":"reviewer"}]}"#,
                #"{"cards":[\#(withoutAssignee),\#(done)],"columns":[{"id":"reviewer"}]}"#
            ),
            (.channelHistory, #"{"messages":[\#(card)]}"#, #"{"messages":[\#(card)]}"#),
        ] {
            let result = try gone.without(Data(before.utf8), to: method)
            #expect(try JSONSerialization.jsonObject(with: result) as? NSDictionary == object(after))
        }
        let projects = Data(
            #"[{"name":"reviewer","bots":["reviewer","qa"],"labels":["reviewer"]}]"#.utf8)
        let result = try gone.without(projects, to: .projectList)
        #expect(
            try JSONSerialization.jsonObject(with: result) as? NSArray
                == JSONSerialization.jsonObject(
                    with: Data(#"[{"name":"reviewer","bots":["qa"],"labels":["reviewer"]}]"#.utf8))
                as? NSArray)
        let bots = Data(#"[{"id":"reviewer"},{"id":"qa"}]"#.utf8)
        #expect(
            try JSONSerialization.jsonObject(with: gone.without(bots, to: .botList)) as? NSArray
                == JSONSerialization.jsonObject(with: Data(#"[{"id":"qa"}]"#.utf8)) as? NSArray)
    }
}
