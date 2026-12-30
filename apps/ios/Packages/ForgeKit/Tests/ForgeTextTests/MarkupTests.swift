@testable import ForgeText
import Repository
import Testing

// What the Mac's reader gives, against its port's (docs/spec-ios.md §8.9).

@Test func aMessageReadsAsItDoesOnTheMac() throws {
    struct Case: Decodable {
        var text: String
        var whole, writing: [String]
    }
    let cases = try Repository.json([Case].self, "crates/forge/tests/phone/markup.json")
    #expect(cases.count > 300)
    for given in cases {
        #expect(Markup(given.text).blocks.map(said) == given.whole, "\(given.text)")
        #expect(Markup(given.text, .writing).blocks.map(said) == given.writing, "\(given.text)")
    }
}

/// What part 2 of docs/design/markdown-screens.md changes in both readers, by
/// examples of its own: these hold whichever fixture is installed.
@Test(arguments: [
    // Code on the bullet's line is the item's, and ends where it closes.
    ("- ```sh\n  @qa\n  ```\n@lead", ["fence 2 5..7 closed prefix 0: marker 0..1, words 1..2: 10..13", "line 0 0: words 20..25"]),
    ("- a\n  ```\n  b\n  ```", ["line 0 2: marker 0..1, words 1..3", "fence 2 9..9 closed: 12..13"]),
    // Code and tables in a quote, which ends where the quote moves.
    ("> ```\n> **a**\n> ```\n> b", ["fence 0 5..5 closed quote 0 1: 8..13", "line 0 0 quote 0 1: words 22..23"]),
    ("> ```\n> a\n~~~\nb\n~~~", ["fence 0 5..5 open quote 0 1: 8..9", "fence 0 13..13 closed: 14..15"]),
    ("> |A|\n> |-|\n> |b|\n  > |c|", [
        "table 0 [left] quote 0 1: words 3..4 bold / words 15..16", "line 0 0 quote 2 1: words 22..25",
    ]),
    // A blank line leaves its list open for them.
    ("1. a\n\n    > ~~~\n    > @b\n    > ~~~\n@c", [
        "line 0 3: marker 0..2, words 2..4", "line 0 0: ",
        "fence 0 15..15 closed quote 3 1: 22..24", "line 0 0: words 35..37",
    ]),
    // A table without its outer pipes, which a quote ends.
    ("A | B\n-|-\na<br>b | `<br>`", [
        "table 0 [left, left]: words 0..1 bold | words 4..5 bold / "
            + "words 10..11, break 11..15, words 15..16 | ticks 19..20, code 20..24, ticks 24..25",
    ]),
    ("|A|\n|-|\n> |b|", ["table 0 [left]: words 1..2 bold / ", "line 0 0 quote 0 1: words 10..13"]),
    ("~~~sh | a\n--|--\n~~~", ["fence 0 3..9 closed: 10..15"]),
    // Marks before a symbol, and underscores around more than a name.
    ("**✓ a**", ["line 0 0: words 2..7 bold"]),
    ("_a b_ __init__", ["line 0 0: words 1..4 italic, words 5..14"]),
    ("**/*.rs 2 * 3", ["line 0 0: words 0..13"]),
    (#"\*a\* \!"#, ["line 0 0: words 1..3, words 4..8"]),
    // Addresses, pictures and footnotes.
    ("(https://x/a_(b)).", ["line 0 0: words 0..1, link 1..16, words 16..18"]),
    ("`https://x` <https://x>", ["line 0 0: ticks 0..1, code 1..10, ticks 10..11, words 11..23"]),
    ("[a]: https://x/_b c_", ["line 0 0: words 0..5, link 5..17, words 17..20"]),
    ("![a](/b)", ["line 0 0: picture 0..2, words 2..3, blank 3..4, address 4..8"]),
    ("[^1]: a <!--\n`b` -->", [
        "line 0 0: mark 0..4, words 4..12", "line 0 0: ticks 13..14, code 14..15, ticks 15..16, words 16..20",
    ]),
] as [(String, [String])])
func aMessageIsReadAsTheDesignSays(_ text: String, _ blocks: [String]) {
    #expect(Markup(text).blocks.map(said) == blocks)
}

/// A name put before a message mustn't change how its first block is read,
/// so what's asked of a bot is found a block at a time.
@Test func aBlockSaysWhetherItsWordsAreRead() {
    func read(_ text: String) -> [String] {
        let source = Source(text)
        var reader = Reader(source: source)
        var (lines, said) = (source.lines[...], [String]())
        while !lines.isEmpty {
            let (_, taken) = reader.block(lines, .whole)
            said.append("\(taken)\(reader.isQuotedCode ? " code" : "")\(reader.isLiteral ? " literal" : "")")
            lines = lines.dropFirst(taken)
        }
        return said
    }
    #expect(read("> ~~~\n> @a\n> ~~~\n> | b |\n> c\nd") == ["3 code", "1 literal", "1", "1"])
    #expect(read("[a]: /b\n[^1]: c\n| d |\n~~~\ne") == ["1 literal", "1", "1 literal", "2"])
}

/// Each block as crates/forge-text/src/markup/phone.rs says it.
private func said(_ block: Markup.Block) -> String {
    switch block {
    case .line(let line):
        var said = "line \(line.indent) \(line.hang)\(quoted(block))"
        if let rule = line.rule { said += " \(rule.rawValue)" }
        return "\(said): \(pieces(line.pieces))"
    case .fence(let fence):
        let code = fence.code.map { "\($0.lowerBound)..\($0.upperBound)" }
        let language = "\(fence.language.lowerBound)..\(fence.language.upperBound)"
        let closed = fence.isClosed ? "closed" : "open"
        let prefix = fence.prefix.map { " prefix \($0.indent): \(pieces($0.pieces))" } ?? ""
        return "fence \(fence.indent) \(language) \(closed)\(quoted(block))\(prefix): "
            + code.joined(separator: ", ")
    case .table(let table):
        let columns = table.columns.map(\.rawValue).joined(separator: ", ")
        let row = { (cells: [Markup.Cell]) in cells.map(pieces).joined(separator: " | ") }
        let rows = table.rows.map(row).joined(separator: " / ")
        return "table \(table.indent) [\(columns)]\(quoted(block)): \(row(table.head)) / \(rows)"
    }
}

private func quoted(_ block: Markup.Block) -> String {
    block.quote.map { " quote \($0.indent) \($0.levels)" } ?? ""
}

private func pieces(_ pieces: [Markup.Piece]) -> String {
    pieces.map { piece in
        var said = "\(piece.look.voice.rawValue) \(piece.at.lowerBound)..\(piece.at.upperBound)"
        if piece.look.bold { said += " bold" }
        if piece.look.italic { said += " italic" }
        if piece.look.struck { said += " struck" }
        return said
    }.joined(separator: ", ")
}

/// A message is read again for each piece of it that comes in: marks that
/// never close mustn't each be looked for to its end. Read in time with the
/// square of their length, these would take minutes.
@Test(.timeLimit(.minutes(1)), arguments: [
    "**a ", "*a ", "~~a ", "[", "[a](", "[a](/b ", "![a", "[a][", "~ ", "|", "<a ", "<!-- ", "\\",
    "( ", "**~~", "*a **b ", "--> <!-- ", "[a][b]", "`", "_a", "__a", "_a b ", "http://", "![a](", "> ",
    "[![a](b)](", "a <!--", "- ",
])
func aLongLineOfOpenMarksIsReadOnce(_ mark: String) {
    let text = String(repeating: mark, count: 10_000)
    #expect(Markup(text, .writing).blocks.count == 1)
    #expect(Markup(String(repeating: mark + "\n", count: 10_000)).blocks.count <= 10_001)
}

@Test func codeHasTheColorsItHasOnTheMac() throws {
    struct Case: Decodable {
        var language, code: String
        var lines: [[String]]
    }
    let cases = try Repository.json([Case].self, "crates/forge/tests/phone/syntax.json")
    #expect(cases.count > 20)
    for given in cases {
        let names = given.language.split(separator: " ").map { String($0) }
        // One that names several is a language with all its words.
        for name in names.isEmpty ? [""] : names {
            var syntax = Syntax(name)
            let lines = given.code.split(separator: "\n", omittingEmptySubsequences: false)
            for (line, parts) in zip(lines, given.lines) {
                let read = syntax.line(String(line)).map {
                    "\($0.part.rawValue) \($0.at.lowerBound)..\($0.at.upperBound)"
                }
                #expect(read == parts, "\(name): \(line)")
            }
            #expect(lines.count == given.lines.count)
        }
    }
}

@Test func whatABotDidIsSaidAsOnTheMac() throws {
    struct Case: Decodable {
        var tool, summary, verb, on: String
    }
    let cases = try Repository.json([Case].self, "crates/forge/tests/phone/steps.json")
    #expect(cases.count > 30)
    for given in cases {
        let step = Step(tool: given.tool, summary: given.summary)
        #expect(step.verb == given.verb && step.on == given.on, "\(given.tool): \(step)")
    }
}

@Test func whatABotDidIsSummedInALine() {
    let steps = { (tools: [String]) in tools.map { Step(tool: $0, summary: "x") } }
    #expect(steps(["read_file", "list_files", "edit_file", "run_command"]).summed()
        == "read 2 files, edited 1, ran 1 command")
    #expect(steps(["edit_file", "write_file"]).summed() == "edited 2 files")
    #expect(steps(["ask_bot"]).summed() == "1 other step")
    #expect(steps(["list_kept_files", "read_kept_file"]).summed() == "read 2 files")
    #expect(steps(["read_card_comments", "read_card_comments"]).summed() == "read comments")
    #expect(steps(["run_command", "read_card_comments", "edit_file", "read_file"]).summed()
        == "read 1 file, edited 1, read comments, ran 1 command")
    // What it writes for the project is no edit of the project's folder.
    #expect(steps(["write_kept_file", "remove_kept_file", "ask_you"]).summed() == "3 other steps")
    #expect(steps(["read_file"]).summed(earlier: 3) == "3 earlier messages, read 1 file")
    let failed = [
        Step(tool: "run_command", summary: "x", isFailed: true),
        Step(tool: "run_command", summary: "x"), Step(tool: "ask_bot", summary: "x"),
    ]
    #expect(failed.summed() == "ran 2 commands, 1 other step, 1 failed")
}
