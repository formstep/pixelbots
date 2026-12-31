import ForgeLink
import Foundation
import Testing

@testable import ForgeText
@testable import ForgeWire

private func memory(_ id: Int, _ whose: String, _ why: String? = nil, _ place: String? = nil) -> String {
    let said = { (text: String?) in text.map { "\"\($0)\"" } ?? "null" }
    return """
        {"id":\(id),"bot":"qa","text":"Note \(id)","tags":["db"],"whose":\(whose),"why":\(said(why)),
        "place":\(said(place)),"tainted":false,"by_you":false,"updated_at_ms":0,"last_used_at_ms":null}
        """
}

private func list(_ memories: [String], gone: String = "") throws -> MemoryList {
    let json = #"{"memories":[\#(memories.joined(separator: ","))],"gone":[\#(gone)],"count":1,"max":200}"#
    return try Wire.decode(MemoryList.self, from: Data(json.utf8))
}

@Test func notesStandByTheProjectTheyCountIn() throws {
    let its = try list([
        memory(1, #""not_known""#), memory(2, #"{"project":"shop"}"#, "the owner said so"),
        memory(3, #""every_project""#), memory(4, #"{"planet":"mars"}"#),
        memory(5, #"{"project":"shop"}"#),
    ])
    #expect(its.groups().map(\.whose.heading) == ["Every project", "shop", "Project not known"])
    #expect(its.groups().map { $0.memories.map(\.id) } == [[3], [2, 5], [1, 4]])
    #expect(its.groups(with: "OWNER db").map { $0.memories.map(\.id) } == [[2]])
    #expect(its.groups(with: "nothing like it").isEmpty)
}

@Test func aNoteSaysWhatItWasLearnedFromAsFarAsThatsKnown() throws {
    for (why, place, said) in [
        ("it failed", "#84", "learned on #84: it failed"),
        ("it failed", "all", "learned in the factory's chat: it failed"),
        ("it failed", nil, "learned: it failed"), (nil, "#84", "learned on #84"),
        (nil, "shop", nil), (nil, nil, nil),
    ] as [(String?, String?, String?)] {
        let one = try list([memory(1, #""every_project""#, why, place)]).memories[0]
        #expect(one.learned(.unknown) == said)
    }
}

@Test func aNoteThatWentSaysHow() throws {
    for (how, said) in [
        ("replaced", "replaced on #88: it moved"), ("dropped", "dropped on #88: it moved"),
        ("made_room", "dropped to make room"), ("deleted", "deleted by you"), ("eaten", "eaten"),
    ] {
        let gone = ##"{"at_ms":1,"how":"\##(how)","why":"it moved","place":"#88","now":null}"##
        let its = try list([], gone: #"{"memory":\#(memory(1, #""not_known""#)),"gone":\#(gone)}"#)
        #expect(its.gone[0].gone.said(.unknown) == said)
    }
}
