import ForgeText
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

/// Each block as crates/forge/src/tui/markup/phone.rs says it.
private func said(_ block: Markup.Block) -> String {
    switch block {
    case .line(let line):
        var said = "line \(line.indent) \(line.hang)"
        if let quote = line.quote { said += " quote \(quote.indent) \(quote.levels)" }
        if let rule = line.rule { said += " \(rule.rawValue)" }
        return "\(said): \(pieces(line.pieces))"
    case .fence(let fence):
        let code = fence.code.map { "\($0.lowerBound)..\($0.upperBound)" }
        let language = "\(fence.language.lowerBound)..\(fence.language.upperBound)"
        let closed = fence.isClosed ? "closed" : "open"
        return "fence \(language) \(closed): \(code.joined(separator: ", "))"
    case .table(let table):
        let columns = table.columns.map(\.rawValue).joined(separator: ", ")
        let row = { (cells: [Markup.Cell]) in cells.map(pieces).joined(separator: " | ") }
        let rows = table.rows.map(row).joined(separator: " / ")
        return "table \(table.indent) [\(columns)]: \(row(table.head)) / \(rows)"
    }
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
    "( ", "**~~", "*a **b ", "--> <!-- ", "[a][b]", "`",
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
    #expect(steps(["read_file"]).summed(earlier: 3) == "3 earlier messages, read 1 file")
    let failed = [
        Step(tool: "run_command", summary: "x", isFailed: true),
        Step(tool: "run_command", summary: "x"), Step(tool: "ask_bot", summary: "x"),
    ]
    #expect(failed.summed() == "ran 2 commands, 1 other step, 1 failed")
}
