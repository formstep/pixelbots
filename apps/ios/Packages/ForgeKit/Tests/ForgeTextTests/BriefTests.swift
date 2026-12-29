import Testing

@testable import ForgeText

// The cases of the Mac's brief.rs and gist.rs, and of the first sentences
// forged tells the lead (crates/forge-testkit/src/overview.rs).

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

@Test(arguments: [
    ("I saw 13 threads and made one card.\n\n- **#2:** a form.",
        "I saw 13 threads and made one card."),
    ("I ran `cargo test. All` in `core.rs`, twice. It exited with 0.",
        "I ran cargo test. All in core.rs, twice."),
    ("Hi! I read all five files.", "I read all five files."),
    ("Done.\n\nThe export is in.", "The export is in."),
    ("Done.", "Done."),
    ("## Review\n\nTwo findings, e.g. a race. Both small.", "Two findings, e.g. a race."),
    ("# All tests pass\n", "All tests pass"),
    ("- [x] Fixed [the race](http://x.y)\n- Two", "Fixed the race"),
    ("- **Fixed it.** Tests pass.\n- Two", "Fixed it."),
    ("1. One is big. Two isn't.", "One is big."),
    ("> Quoted words. And more.", "Quoted words."),
    ("```\nls -la\n```\nIt lists files", "It lists files"),
    ("| a | b |\n|---|---|\n| 1 | 2 |\n\nThe table says it.", "The table says it."),
    ("**All good. Nothing broke.** It took a day.", "All good. Nothing broke."),
    ("It's in. **Two things** are left.", "It's in."),
    ("~~Ship today~~", "~~Ship today~~"),
    ("~~Ship today.~~ Ship tomorrow.", "~~Ship today.~~"),
    ("~~Ship today. Not tomorrow.~~ Wait for review.", "~~Ship today. Not tomorrow.~~"),
    ("~~Ship **today.** Not tomorrow.~~ Wait for review.", "~~Ship today. Not tomorrow.~~"),
    ("~~Read [the plan.](/plan) Not `the spec`. Ship.~~ Wait for review.",
        "~~Read the plan. Not the spec. Ship.~~"),
    ("**~~Ship today~~**", "~~Ship today~~"),
    ("- [x] ~~Ship today~~", "~~Ship today~~"),
    ("", nil), ("\n\n", nil), ("---", nil), ("```\nls\n```", nil),
] as [(String, String?)])
func aReplysGistIsTheMacs(_ reply: String, _ words: String?) {
    #expect(gist(reply) == words)
}

/// With no sentence in it, its row says what it has, not an older message.
@Test func aMessageOfCodeAloneBeginsWithItsCode() {
    #expect(beginning(of: "```sh\n\ncargo  test\nls\n```") == "cargo test")
    #expect(beginning(of: "| **a** | b |\n|---|---|\n| 1 | 2 |") == "a, b")
    #expect(beginning(of: "---") == "---")
    #expect(beginning(of: " \n") == nil)
}
