import Repository
import Testing

@testable import ForgeText

/// Given by `forge_text`'s own readers (crates/forge-text/src/markup/phone.rs).
@Test func aPagesBotIsNamedWhereTheMacWouldNameIt() throws {
    struct Case: Decodable {
        var text: String
        var whole: String
    }
    let cases = try Repository.json([Case].self, "crates/forge/tests/phone/recipients.json")
    #expect(!cases.isEmpty)
    for one in cases {
        #expect(addressed(one.text, to: "tester").utf8.elementsEqual(one.whole.utf8), "\(one.text)")
    }
}
