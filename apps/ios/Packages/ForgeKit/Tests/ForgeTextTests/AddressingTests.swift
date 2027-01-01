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

/// Given by `card_spans`, which the Mac reads a message by.
@Test func aTextNamesTheCardsTheMacReadsInIt() throws {
    struct Case: Decodable {
        var text: String
        var cards: [Int]
    }
    let cases = try Repository.json([Case].self, "crates/forge/tests/phone/cards.json")
    #expect(!cases.isEmpty)
    for one in cases { #expect(cardsNamed(in: one.text) == one.cards, "\(one.text)") }
}

@Test(arguments: ["```\n@qa go\n```", "~~~\n@qa\n~~~", "| A |\n|---|\n| `@qa` |"])
func wordsBeforeCodeWakeNoNameInIt(text: String) {
    #expect(leading("#85", text) == "#85\n\(text)")
    #expect(leading("#85", "go on") == "#85 go on")
}
