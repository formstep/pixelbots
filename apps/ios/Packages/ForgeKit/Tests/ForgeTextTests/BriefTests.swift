import Repository
import Testing

@testable import ForgeText

// The cases of the Mac's brief.rs, and the first sentences the Mac and forged
// are tested with (crates/forge-testkit/src/overview.rs).

@Test(arguments: [
    ("# **Why**\n- [x] _two words_ and `file.rs`\n> Next sentence.",
        "Why two words and file.rs Next sentence."),
    ("[the guide](https://example.com) and https://bare.example/a",
        "the guide and https://bare.example/a"),
    ("~~do not ship~~, **ship** later", "~~do not ship~~, ship later"),
    ("```sh\nignored\n```\nCountry | Separator\n---|---\nNorway | ;\n\nRead this.", "Read this."),
    ("![Export button](https://example.com/a.png)", "Export button"),
    ("[unclosed **word** &amp; <tag>\n\\*literal* __init__",
        "[unclosed word &amp; <tag> *literal* __init__"),
    ("\n\n---\n```\nonly code\n```", nil),
    ("first. Second.\nthird  line", "first. Second. third line"),
    // What hides is marked here too.
    ("a\u{202E}b", "a⟨U+202E⟩b"),
] as [(String, String?)])
func aLineOrTwoHasTheWordsWithoutTheirMarks(_ text: String, _ words: String?) {
    #expect(brief(text) == words)
}

@Test func aMessageBeginsWithTheSentenceItDoesOnTheMac() throws {
    struct Case: Decodable {
        var text: String
        var sentence: String?
    }
    let cases = try Repository.json([Case].self, "crates/forge/tests/phone/first-sentences.json")
    #expect(cases.count > 40)
    for given in cases {
        #expect(gist(given.text) == given.sentence, "\(given.text)")
        // Where there's room for more, the same sentence is first.
        guard let sentence = given.sentence else { continue }
        #expect(fromFirstSentence(given.text)?.hasPrefix(sentence) == true, "\(given.text)")
    }
}

/// On a bot's page, in the two lines under a card.
@Test(arguments: [
    ("## Result\n\nThe export **works**. The tests are next.\n\n## Open\n- [ ] `docs`",
        "The export works. The tests are next. Open docs"),
    ("Yes.\n\n```\nls\n```\nIt lists files.", "Yes. It lists files."),
    ("# Yes\n## It works", "Yes It works"),
    ("~~Ship today.~~ Wait.", "~~Ship today.~~ Wait."),
    ("```sh\ncargo test\n```", "cargo test"),
    (" \n", nil),
] as [(String, String?)])
func aMessageGoesOnFromItsFirstSentence(_ text: String, _ words: String?) {
    #expect(fromFirstSentence(text) == words)
}

/// With no sentence in it, its row says what it has, not an older message.
@Test func aMessageOfCodeAloneBeginsWithItsCode() {
    #expect(beginning(of: "```sh\n\ncargo  test\nls\n```") == "cargo test")
    #expect(beginning(of: "| **a** | b |\n|---|---|\n| 1 | 2 |") == "a, b")
    #expect(beginning(of: "---") == "---")
    #expect(beginning(of: " \n") == nil)
}
