import Foundation
import Testing

@testable import ForgeText
@testable import ForgeWire

private let leader = Leader.bot(lead)
private let moment = Moment(
    Date(timeIntervalSince1970: 100_000),
    calendar: {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = .gmt
        return calendar
    }())
private let onCard = AskPlace(card: 85, title: "Check the file in Excel", project: "shop")

private func page(
    _ ask: String, by bot: String = "qa", _ place: AskPlace = onCard
) throws -> AskPage {
    let info = try Wire.decode(
        ApprovalInfo.self,
        from: Data(
            """
            {"id": 3, "run": 148, "requested_by": "\(bot)", "channel": "#85", "ask": \(ask),
             "created_at_ms": 95460000}
            """.utf8))
    return AskPage(info, place, leader, moment)
}

private func permission(_ target: String) -> String {
    #"{"kind": "permission", "tool": "t", "reason": "check the export", "keep": {"rules": []}, "target": \#(target)}"#
}

private func fact(_ page: AskPage, _ name: String) -> String? {
    page.facts.first { $0.name == name }?.value
}

private func inBox(_ page: AskPage, _ name: String) -> String? {
    page.box.lazy.compactMap { part in
        if case .facts(let facts) = part { facts.first { $0.name == name }?.value } else { nil }
    }.first
}

@Test func aCommandStandsWholeAndSaysWhatAYesCovers() throws {
    let line = "cargo test --workspace --locked"
    let asked = try page(
        permission(#"{"kind": "command", "line": "\#(line)", "asking": ["\#(line)"], "cwd": "~/code/shop"}"#))
    #expect(asked.head == "qa wants to run a command")
    #expect(asked.place == "shop · #85 Check the file in Excel")
    #expect(
        asked.box == [
            .command(line),
            .facts([Fact("in", "`~/code/shop`"), Fact("reason", "check the export")]),
        ])
    #expect(
        asked.facts == [
            Fact("as", "you, on your Mac"), Fact("covers", "this one call"), Fact("asked", "02:31"),
        ])
    #expect(asked.answers == .signed("Allow once", "Deny"))
    #expect(asked.isOff && asked.onMac == nil && asked.bot == "qa")
}

@Test func aCommandSaysWhichPartsAskAndWhatTheyreGiven() throws {
    let asked = try page(
        permission(
            """
            {"kind": "command", "line": "ls && a`b", "asking": ["a`b", "c"], "cwd": "/",
             "given": [{"command": "a`b", "secrets": ["TOKEN", "KEY"]}]}
            """))
    #expect(fact(asked, "asking") == "`a⟨U+0060⟩b`\n`c`")
    #expect(fact(asked, "gives") == "TOKEN, KEY to `a⟨U+0060⟩b`")
}

/// So that none passes for what the bot wrote.
@Test func whatHidesInACommandStandsApart() {
    let parts = { (text: String) in markedApart(text).map { "\($0.isMark ? "!" : "")\($0.text)" } }
    #expect(parts("a b") == ["a b"])
    #expect(parts("a\nb\tc") == ["a", "!␊\n", "b", "!␉", "c"])
    #expect(parts("a\u{202E}b") == ["a", "!⟨U+202E⟩", "b"])
    #expect(parts("␊") == ["␊"], "one the bot wrote is no mark")
    #expect(parts("e\u{301}⚠\u{FE0F}") == ["e\u{301}⚠\u{FE0F}"])
    #expect(parts("\u{FE0F}") == ["!⟨U+FE0F⟩"])
    for text in ["a\nb\tc", "a\u{202E}\u{202E}b", "⚠\u{FE0F}x\r\n"] {
        let said = markedApart(text).map(\.text).joined().replacing("␊\n", with: "␊")
        #expect(said == marked(text, .one))
    }
}

@Test func aWriteShowsItsChange() throws {
    let write = { (more: Int) in
        permission(
            """
            {"kind": "file", "op": "write", "path": "docs/_redirects", "write": {"new": false,
             "empty": false, "added": 1, "removed": 0, "more": \(more),
             "diff": [{"kind": "added", "line": 8, "text": "x"}]}}
            """)
    }
    let whole = try page(write(0))
    #expect(whole.head == "qa wants to write a file")
    #expect(
        whole.box.prefix(2) == [
            .exact("docs/_redirects"), .change([DiffLine(kind: .known(.added), line: 8, text: "x")]),
        ])
    #expect(fact(whole, "write") == "adds 1 line" && fact(whole, "covers") == "this one write")
    // Not all of it came, so nothing here covers it.
    for (more, says) in [
        (12, "12 more changed lines aren't shown here."), (1, "1 more changed line isn't shown here."),
    ] {
        let cut = try page(write(more))
        #expect(cut.answers == nil && fact(cut, "covers") == nil)
        #expect(cut.onMac == .init(head: says, why: "Your Mac shows the whole change."))
    }
    let read = try page(permission(#"{"kind": "file", "op": "read", "path": "a"}"#))
    #expect(read.head == "qa wants to read a file" && fact(read, "covers") == "this one call")
    let unsaid = try page(permission(#"{"kind": "file", "op": "write", "path": "a"}"#))
    #expect(unsaid.warnings.count == 1)
}

@Test(arguments: [
    (true, true, 0, 0, "a new file, empty"), (true, false, 12, 0, "a new file of 12 lines"),
    (false, true, 0, 3, "leaves it empty: takes away 3 lines"),
    (false, false, 0, 0, "changes nothing"), (false, false, 0, 1, "takes away 1 line"),
    (false, false, 19, 4, "adds 19 lines, takes away 4"),
])
func aChangeIsCountedInLines(new: Bool, empty: Bool, added: Int, removed: Int, says: String) {
    let write = Ask.Write(new: new, empty: empty, added: added, removed: removed, diff: [], more: 0)
    #expect(write.words == says)
}

@Test func aCardThatStartsWorkSaysSoFirst() throws {
    let card = { (ready: String) in
        permission(
            """
            {"kind": "card", "project": "shop", "title": "Export", "description": "Add it.",
             "labels": ["ui", "export"]\(ready)}
            """)
    }
    let ready = try page(card(#", "ready": {"assignee": "developer", "starts": "a run of developer"}"#), by: "lead")
    #expect(ready.head == "lead wants to create a card, which starts work")
    #expect(ready.box.prefix(2) == [.title("Export"), .words("Add it.")])
    #expect(inBox(ready, "labels") == "ui, export")
    #expect(ready.facts.map(\.name) == ["in", "for", "as", "asked"])
    #expect(fact(ready, "in") == "Ready of the shop board")
    let workflow = try page(card(#", "ready": {"assignee": "developer", "starts": "workflow feature"}"#))
    #expect(fact(workflow, "starts") == "workflow feature")
    let backlog = try page(card(""))
    #expect(backlog.head == "qa wants to create a card")
    #expect(fact(backlog, "in") == "Backlog of the shop board")
}

@Test func aMoveSaysWhatItStarts() throws {
    let move = { (to: String, starts: String, sets: String) in
        permission(
            """
            {"kind": "move", "card": 61, "project": "shop", "from": "in_progress", "to": "\(to)",
             "title": "Orders", "description": "One row.", "priority": "high", "tainted": true,
             "starts": [\(starts)], "sets_off": [\(sets)]}
            """)
    }
    let starts = """
        {"card": 62, "title": "x", "bot": "developer", "starts": "a run of developer", "after": [61, 63]}
        """
    let done = try page(move("done", starts, #"{"routine": "draft", "starts": "writer"}"#))
    #expect(done.head == "qa wants to move card #61, which starts work")
    #expect(fact(done, "from") == "In progress to Done")
    #expect(
        fact(done, "starts")
            == "developer on #62 once #61 and #63 are done\nwriter by the routine `draft`")
    #expect(done.warnings.count == 1 && inBox(done, "for") == "nobody")
    let quiet = try page(move("review", "", ""))
    #expect(quiet.head == "qa wants to move card #61")
    #expect(quiet.warnings.isEmpty && fact(quiet, "starts") == nil && quiet.box.first == .title("Orders"))
    #expect(try fact(page(move("ready", "", "")), "starts") == "nothing: no bot is assigned to it")
}

@Test func anEditSaysEachFieldAsItWouldBeAndIs() throws {
    let edit = try page(
        permission(
            """
            {"kind": "edit", "card": 61, "project": "shop", "title": "Export", "new_title": "Exports",
             "labels": {"was": [], "now": ["api"]}, "priority": null,
             "assignee": {"was": {"bot": "qa"}, "now": null}}
            """))
    #expect(edit.head == "qa wants to edit card #61")
    #expect(inBox(edit, "title") == "Exports\nwas Export")
    #expect(inBox(edit, "labels") == "api\nwas none")
    #expect(inBox(edit, "for") == "nobody\nwas qa")
}

@Test func aCallsArgumentsStandALineEach() throws {
    #expect(
        arguments(#"{"to": "a@b.c", "body": "x, \"y\": {z}", "deep": {"a": [1, 2]}, "n": 5}"#)
            == "to: \"a@b.c\"\nbody: \"x, \\\"y\\\": {z}\"\ndeep: {\"a\": [1, 2]}\nn: 5")
    #expect(arguments("{}") == "")
    #expect(arguments("[1, 2]") == "[1, 2]")
    #expect(arguments(#"{"a": "b"#) == #"{"a": "b"#)
    let tool = try page(
        permission(#"{"kind": "tool", "server": "gmail", "tool": "send", "arguments": "{\"to\": 1}"}"#))
    #expect(tool.head == "qa wants to call the MCP tool `send`")
    #expect(fact(tool, "on") == "gmail, as you connected it" && tool.box.first == .exact("to: 1"))
}

@Test func theOtherSignedAsksSayWhatEachAnswerDoes() throws {
    let budget = try page(
        #"{"kind": "budget", "budget": "x", "reached": "its tool-call budget (150 calls)", "more": "150 more tool calls"}"#)
    #expect(budget.head == "qa reached its tool-call budget (150 calls) · run #148")
    #expect(budget.answers == .signed("Go on with 150 more tool calls", "Stop the run"))
    #expect(budget.box.isEmpty)
    let gate = try page(
        #"{"kind": "gate", "workflow": "feature", "run": 3, "step": "approve-mock", "commit": "1a2b3c4d5e"}"#,
        by: "forge")
    #expect(
        gate.head
            == "workflow `feature` #3 waits for your OK at `approve-mock`, its branch at `1a2b3c4`")
    #expect(gate.bot == nil && gate.answers == .signed("Pass it", "Stop it there"))
    let start = try page(
        """
        {"kind": "run_start", "bot": "reviewer", "by": "designer", "channel": "checkout", "run": 1,
         "text": "Look.", "trust": "bot", "model": "sonnet", "project": "checkout",
         "folder": {"name": "shop", "linked": false}, "tainted": true}
        """)
    #expect(start.head == "designer asks reviewer for work in checkout" && start.bot == "designer")
    #expect(fact(start, "starts") == "reviewer on sonnet in checkout")
    #expect(fact(start, "in") == "your checkout of shop")
    #expect(fact(start, "reads it") == "as designer's words, not yours")
    #expect(start.warnings.count == 2)
}

@Test func aQuestionStandsInTheBoxAndNeverAtTheHead() throws {
    let ask = #"{"kind": "question", "about": "which button to use", "question": "Which one?\nThis?", "choices": ["Black"], "tainted": true}"#
    let asked = try page(ask)
    #expect(asked.head == "qa asks which button to use")
    #expect(asked.box == [.words("Which one?\nThis?")] && asked.answers == .choices(["Black"]))
    #expect(fact(asked, "holds") == "#85, until you answer" && asked.warnings.count == 1)
    #expect(asked.isOff)
    let inChat = try page(ask, AskPlace(chat: "the factory's chat"))
    #expect(inChat.place == "The factory's chat")
    #expect(fact(inChat, "holds") == "qa's run #148, until you answer")
}

@Test func aMentionSaysWhere() throws {
    let asked = try page(
        #"{"kind": "mention", "bot": "lead", "channel": "all", "run": 1, "text": "@you look"}"#, by: "lead")
    #expect(asked.head == "lead mentioned you in the factory's chat")
    #expect(asked.answers == .mention(in: "the factory's chat") && asked.place == nil)
}

// MARK: Whether it's done

private func done(_ more: String = "", branch: String = "null", worksOn: String = #""reviewer""#) -> String {
    """
    {"kind": "done", "card": 80, "title": "Refund", "starts": [], "branch": \(branch),
     "works_on": \(worksOn)\(more)}
    """
}

private func branch(_ comesIn: String = "null", files: String = "null", more: String = "") -> String {
    #"{"name": "forge/card-80", "onto": "main", "files": \#(files), "comes_in": \#(comesIn)\#(more)}"#
}

@Test func whetherACardIsDoneIsForgesQuestion() throws {
    let head = { (more: String) in try page(done(more)).head }
    #expect(try head(#", "said": {"bot": "reviewer", "text": "x"}"#) == "reviewer finished #80. Is it done?")
    #expect(try head("") == "#80 is finished. Is it done?")
    #expect(try head(#", "workflow": "a\u202Eb""#) == "#80 has gone through a⟨U+202E⟩b. Is it done?")
    #expect(
        try head(#", "workflow": "x", "missed": {"again": true}"#)
            == "#80 didn't come in, twice in a row. Try again?")
    #expect(try head(#", "missed": {"again": false}"#) == "#80 is finished. Is it done?")
}

/// It brings work into your files, which a phone never does.
@Test func aCardsYesIsTheMacsAndItsNoIsHere() throws {
    let asked = try page(done(#", "said": {"bot": "reviewer", "text": "It reads well."}"#))
    #expect(asked.answers == .notYet(card: 80) && !asked.isOff)
    #expect(asked.onMac?.head == "Say it's done on your Mac")
    #expect(asked.place == "shop · Refund" && asked.box == [.words("It reads well.")])
    // Nobody would work on with what you write.
    #expect(try page(done(worksOn: "null")).answers == nil)
}

@Test func aYesSaysWhatItBringsIn() throws {
    let says = { (branch: String, more: String) in fact(try page(done(more, branch: branch)), "done") }
    let way = { (more: String) in #"{"folder": "~/shop", "yours": "along", "checks": ["cargo test"]\#(more)}"# }
    #expect(
        try says(branch(way("")), "")
            == "brings it into main if `cargo test` passes; your files in `~/shop` change with it")
    #expect(
        try says(branch(way(#", "after": 79"#).replacing(#""along""#, with: #"{"on_branch": "fix"}"#)), "")
            == "brings it into main after #79, if `cargo test` passes; "
            + "`~/shop` is on fix: your files stay as they are")
    #expect(
        try says(branch(#"{"folder": "~/shop", "yours": "on_none"}"#), "")
            == "brings it into main, not tested; `~/shop` is on no branch: your files stay as they are")
    #expect(
        try says(branch(more: #", "by_pull_request": true"#), "")
            == "brings nothing into main: that takes a pull request")
    let starts = #", "starts": [{"card": 83, "title": "x", "bot": "developer", "starts": "a run of developer"}]"#
        + #", "stays": [{"card": 84, "why": "it has no bot"}]"#
    let next = #"{"kind": "done", "card": 80, "title": "x"\#(starts)}"#
    #expect(try fact(page(next), "done") == "starts developer on #83")
    #expect(try fact(page(next), "then") == "#84 stays in Ready: it has no bot")
    #expect(try says(branch(files: "[]"), "") == nil)
    #expect(try page(done(branch: branch(way("")))).onMac?.why == "That brings its changes into your files.")
}

@Test func itsFilesAreNamedUpToFive() throws {
    let file = { (number: Int, both: Bool) in
        #"{"file": {"path": "f\#(number)", "lines": {"added": 84, "removed": 3}}, "both": \#(both)}"#
    }
    let changed = { (files: [String]) in
        fact(try page(done(branch: branch(files: "[\(files.joined(separator: ","))]"))), "changed")
    }
    #expect(
        try changed([file(1, false), file(2, true)])
            == "`f2` +84 −3 · main changed it too\n`f1` +84 −3")
    #expect(try changed((1...7).map { file($0, false) })?.hasSuffix("`f5` +84 −3\n2 more on your Mac") == true)
    #expect(try changed([]) == "no files")
    #expect(try fact(page(done(branch: branch())), "changed") == "what changed can't be read")
    #expect(
        try fact(page(done(#", "edited": [{"path": "a.png", "deleted": true}]"#)), "changed") == "`a.png` deleted")
}

// MARK: What's never answered here

@Test func whatBotsMayDoIsTheMacs() throws {
    let trust = try page(
        #"{"kind": "trust", "path": "bots/developer/bot.toml", "change": "changed", "sha256": "x", "more": 2}"#,
        by: "forge", AskPlace())
    #expect(trust.head == "`bots/developer/bot.toml` changed outside Forge" && trust.place == nil)
    #expect(trust.answers == nil && trust.bot == nil)
    #expect(trust.onMac?.why == "What your bots may do is never decided from a phone.")
    #expect(trust.notes.first == "2 more changed lines aren't shown here." && trust.notes.count == 2)
    let term = try page(
        #"{"kind": "term", "bot": "qa", "term": "order", "avoid": [], "file": "g.md", "reason": "x", "tainted": false}"#)
    #expect(term.head == "qa proposes the glossary term `order`" && term.answers == nil && term.onMac != nil)
}

@Test func whatTheAppDoesntKnowIsNeverGuessedAt() throws {
    let new = try page(#"{"kind": "oracle", "says": "@you"}"#)
    #expect(new.head == "Something new waits for you" && new.place == "qa · 02:31")
    #expect(new.answers == nil && new.box.isEmpty && new.facts.isEmpty)
    #expect(new.onMac?.why == "This version of the app can't show it. Updating the app may.")
    // It shows what it knows, and takes no answer.
    let more = try page(
        #"{"kind": "budget", "budget": "x", "reached": "its budget", "more": "x", "also": 1}"#)
    #expect(more.head == "qa reached its budget · run #148" && more.answers == nil)
    #expect(more.onMac?.why == "This version of the app can't show all of it. Updating the app may.")
}
