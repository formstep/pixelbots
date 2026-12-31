import AskSamples
import Foundation
import Repository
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
            .facts([Fact("in", "`~/code/shop`"), Fact("reason", "check the export", .theirs)]),
        ])
    #expect(
        asked.facts == [
            Fact("as", "you, on your Mac"), Fact("covers", "this one call"), Fact("asked", "02:31"),
        ])
    #expect(asked.answers == .signed("Allow once", "Deny"))
    #expect(asked.isOff(.notYet, canSend: true) && asked.onMac == nil && asked.bot == "qa")
    #expect(asked.under(.notYet, canSend: true) == [AskPage.cantYet])
    #expect(asked.under(.notYet, canSend: false) == [AskPage.cantYet])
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
    #expect(
        whole.facts == [
            Fact("in", "the project"), Fact("write", "adds 1 line"),
            Fact("covers", "this one write"), Fact("asked", "02:31"),
        ])
    // Not all of it came, so nothing here covers it.
    for (more, says) in [
        (12, "12 more changed lines aren't shown here."), (1, "1 more changed line isn't shown here."),
    ] {
        let cut = try page(write(more))
        #expect(cut.answers == nil && cut.facts.map(\.name) == ["in", "write", "asked"])
        #expect(cut.onMac == .init(head: says, why: "Your Mac shows the whole change."))
    }
    // Nor does it in a card's text.
    let edit = try page(
        permission(
            """
            {"kind": "edit", "card": 61, "project": "shop", "title": "Export", "description":
             {"new": false, "empty": false, "added": 14, "removed": 0, "more": 12,
              "diff": [{"kind": "added", "line": 8, "text": "x"}]}}
            """))
    #expect(edit.answers == nil && edit.under.isEmpty)
    #expect(edit.box.contains(.change([DiffLine(kind: .known(.added), line: 8, text: "x")])))
    #expect(
        edit.onMac
            == .init(
                head: "12 more changed lines aren't shown here.", why: "Your Mac shows the whole change."))
    let read = try page(permission(#"{"kind": "file", "op": "read", "path": "a"}"#))
    #expect(read.head == "qa wants to read a file" && fact(read, "covers") == "this one call")
    #expect(fact(read, "in") == "the project")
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
    // Its title may be a bot's words: it's in the box, and only there.
    #expect(inBox(done, "starts") == "a run of developer once #61 and #63 are done, on #62 x")
    let own = starts.replacing("62", with: "61").replacing("[61, 63]", with: "[]")
        .replacing("a run of developer", with: "workflow feature")
    #expect(try inBox(page(move("ready", own, "")), "starts") == "workflow feature for developer")
    let titled = starts.replacing(#""x""#, with: #""a `b`\u202E""#)
    let box = try page(move("done", titled, "")).box
    #expect(
        box.contains(
            .facts([
                Fact(
                    "starts", "a run of developer once #61 and #63 are done, on #62 a `b`⟨U+202E⟩",
                    .theirs)
            ])))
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

/// Letter for letter as crates/forge/src/asks/cards.rs (`description_words`).
@Test(arguments: [
    (false, true, 0, 3, "taken away: 3 lines"), (true, false, 12, 0, "a new one of 12 lines"),
    (false, false, 1, 1, "takes away 1 line, adds 1"), (false, false, 2, 0, "takes away 0 lines, adds 2"),
])
func aCardsDescriptionIsNoFile(new: Bool, empty: Bool, added: Int, removed: Int, says: String) throws {
    let write = #"{"new": \#(new), "empty": \#(empty), "added": \#(added), "removed": \#(removed), "#
        + #""diff": [{"kind": "added", "line": 1, "text": "x"}], "more": 0}"#
    let edit = try page(
        permission(
            #"{"kind": "edit", "card": 61, "project": "shop", "title": "Export", "description": \#(write)}"#))
    #expect(fact(edit, "text") == says)
    #expect(edit.box.contains(.change([DiffLine(kind: .known(.added), line: 1, text: "x")])))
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
    #expect(gate.under == ["Stopped there, it waits for you, and resuming it asks again."])
    let start = try page(
        """
        {"kind": "run_start", "bot": "reviewer", "by": "designer", "channel": "checkout", "run": 1,
         "text": "Look.", "trust": "bot", "model": "sonnet", "project": "web",
         "folder": {"name": "shop", "linked": false}, "tainted": true}
        """)
    #expect(start.head == "designer asks reviewer for work in checkout" && start.bot == "designer")
    #expect(fact(start, "starts") == "reviewer on sonnet in checkout, for web")
    #expect(fact(start, "in") == "the folder shop")
    #expect(fact(start, "reads it") == "as designer's words, not yours")
    #expect(start.warnings.count == 2)
    let here = #"{"kind": "run_start", "bot": "a", "by": "b", "channel": "all", "text": "x", "project": "web""#
    #expect(
        try fact(page(here + #", "folder": {"name": "shop", "linked": true}}"#), "in")
            == "your checkout of shop")
    #expect(try fact(page(here + "}"), "in") == "no folder: web has none")
}

/// What hides in a name or in a bot's few words is marked at the head too.
@Test func whatHidesInAHeadIsMarked() throws {
    let start = try page(
        #"{"kind": "run_start", "bot": "q\u202Ea", "by": "l\u200Bd", "channel": "all", "text": "x", "tainted": true}"#)
    #expect(start.head == "l⟨U+200B⟩d asks q⟨U+202E⟩a for work in the factory's chat")
    #expect(fact(start, "starts") == "q⟨U+202E⟩a in the factory's chat")
    #expect(start.warnings.first?.hasPrefix("l⟨U+200B⟩d had read content from outside: q⟨U+202E⟩a") == true)
    let question = try page(
        #"{"kind": "question", "about": "which\u200B mock", "question": "Which?", "choices": []}"#)
    #expect(question.head == "qa asks which⟨U+200B⟩ mock")
}

@Test func aQuestionStandsInTheBoxAndNeverAtTheHead() throws {
    let ask = #"{"kind": "question", "about": "which button to use", "question": "Which one?\nThis?", "choices": ["Black"], "tainted": true}"#
    let asked = try page(ask)
    #expect(asked.head == "qa asks which button to use")
    #expect(asked.box == [.words("Which one?\nThis?")] && asked.answers == .choices(["Black"]))
    #expect(fact(asked, "holds") == "#85, until you answer" && asked.warnings.count == 1)
    #expect(asked.isOff(.notYet, canSend: true))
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
        try head(#", "workflow": "x", "missed": \#(Asks.missed(#""gone""#, again: true))"#)
            == "#80 didn't come in, twice in a row. Try again?")
    #expect(try head(#", "missed": \#(Asks.missed(#""gone""#))"#) == "#80 is finished. Is it done?")
}

/// It brings work into your files, which a phone never does.
@Test func aCardsYesIsTheMacsAndItsNoIsHere() throws {
    let asked = try page(done(#", "said": {"bot": "reviewer", "text": "It reads well."}"#))
    #expect(asked.answers == .notYet(card: 80) && !asked.isOff(.notYet, canSend: true))
    #expect(asked.onMac?.head == "Say it's done on your Mac")
    #expect(asked.place == "shop · Refund" && asked.box == [.words("It reads well.")])
    #expect(asked.under == ["Say what's missing, and reviewer works on."])
    #expect(asked.under(.notYet, canSend: true) == asked.under)
    // Where nothing can be sent it's off, and nothing asks you to write.
    #expect(asked.isOff(.notYet, canSend: false) && asked.under(.notYet, canSend: false) == [AskPage.cantYet])
    // Nobody would work on with what you write.
    let nobody = try page(done(worksOn: "null"))
    #expect(nobody.answers == nil && nobody.under.isEmpty)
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
            == "brings nothing into main: that takes a pull request; "
            + "Forge doesn't open one yet: `forge/card-80` stays for you")
    let starts = #", "starts": [{"card": 83, "title": "x", "bot": "developer", "starts": "a run of developer"}]"#
        + #", "stays": [{"card": 84, "why": "it has no bot"}]"#
    let next = #"{"kind": "done", "card": 80, "title": "x"\#(starts)}"#
    #expect(try fact(page(next), "done") == "starts developer on #83")
    #expect(try page(next).notes == ["#84 stays in Ready: it has no bot"])
    // It changed nothing, whether its files say so or only their number.
    #expect(try says(branch(way(""), files: "[]"), "") == nil)
    #expect(try says(branch(way(""), more: #", "changed": {"files": 0, "added": 0, "removed": 0}"#), "") == nil)
}

/// Only what's so: into your files, only if they change with it.
@Test func whatTheMacsYesDoesIsSaidOnlyWhereItsSo() throws {
    let why = { (branch: String) in try page(done(branch: branch)).onMac }
    let on = "Say it's done on your Mac"
    #expect(
        try why(branch(Asks.comesIn()))
            == .init(head: on, why: "That brings its changes into your files."))
    for other in [
        branch(Asks.comesIn(yours: #""on_none""#)), branch(Asks.comesIn(yours: #"{"on_branch": "fix"}"#)),
        branch(Asks.comesIn(inTheWay: #"["a.rs"]"#)), branch(Asks.comesIn(), files: "[]"),
        branch(more: #", "by_pull_request": true"#), "null",
    ] {
        #expect(try why(other) == .init(head: on, why: nil), "\(other)")
    }
    let again = #", "missed": \#(Asks.missed(#""gone""#, again: true))"#
    let asked = try page(done(again, branch: branch(Asks.comesIn())))
    #expect(asked.onMac?.head == "Answer this on your Mac")
    #expect(fact(asked, "done") == nil && fact(asked, "try again")?.hasPrefix("brings it into main") == true)
    #expect(asked.under == ["Say what to do, and reviewer works on."])
}

/// The Mac offers no yes then, so nothing here says what one would do.
@Test(arguments: [
    (Asks.comesIn(gone: true), "The branch `main` is gone, so there's nowhere to bring it."),
    (
        Asks.comesIn(unlinked: true),
        "The folder `/shop` isn't linked any more, so there's nowhere to bring it."
    ),
])
func workWithNowhereToGoTakesNoYes(comesIn: String, says: String) throws {
    let next = #", "stays": [{"card": 84, "why": "it has no bot"}]"#
    let asked = try page(done(next, branch: branch(comesIn)))
    #expect(asked.warnings == [says])
    #expect(asked.onMac == nil && asked.answers == .notYet(card: 80))
    #expect(asked.facts.map(\.name) == ["changed", "asked"])
    #expect(asked.notes == ["`main` has moved on by 4 commits. They're merged with it first."])
    #expect(
        asked.under == [
            "Say what's missing, and reviewer works on.",
            "It takes no yes until there's a place to bring it.",
        ])
    #expect(
        asked.under(.notYet, canSend: false)
            == [AskPage.cantYet, "It takes no yes until there's a place to bring it."])
}

@Test func filesOfYoursInTheWayAreNamed() throws {
    let warnings = { (files: String) in
        try page(done(branch: branch(Asks.comesIn(inTheWay: files)))).warnings
    }
    let until = "Until you commit or stash them, a yes brings nothing in."
    #expect(
        try warnings(#"["a.rs"]"#)
            == ["`a.rs` has changes of yours that aren't committed. \(until)"])
    #expect(
        try warnings(#"["a.rs", "b.rs", "c.rs", "d.rs"]"#)
            == ["`a.rs`, `b.rs`, `c.rs` and `d.rs` have changes of yours that aren't committed. \(until)"])
}

/// Why it didn't come in, in the words of crates/forge/src/arrivals.rs.
@Test func whatDidntComeInSaysWhy() throws {
    let asked = { (why: String, again: Bool) in
        try page(done(#", "missed": \#(Asks.missed(why, again: again))"#))
    }
    let when = "It didn't come in at 02:30. Nothing of yours has changed."
    let check = { (more: String) in
        #"{"check": {"command": "cargo test", "printed": "one\n\ntwo\u001b\n\n"\#(more)}}"#
    }
    let failed = try asked(check(""), false)
    #expect(failed.warnings == [when, "`cargo test` failed."])
    #expect(failed.box == [.facts([Fact("printed", "one\n\ntwo␛", .printed)])])
    #expect(try asked(check(""), true).warnings == ["`cargo test` failed again. Nothing of yours has changed."])
    #expect(
        try asked(check(#", "ran_out_ms": 1800000"#), false).warnings.last
            == "`cargo test` took longer than 30 minutes.")
    #expect(
        try asked(check(#", "ran_out_ms": 1000"#), false).warnings.last
            == "`cargo test` took longer than 1 second.")
    let conflicts = try asked(#"{"conflicts": {"files": ["a.rs", "b.rs"]}}"#, false)
    #expect(conflicts.warnings == [when, "It conflicts with `main`."])
    #expect(conflicts.box == [.facts([Fact("conflicts", "`a.rs`\n`b.rs`")])])
    let trouble = { (moved: Bool) in
        #"{"other": {"said": "Git refused to merge it.", "to_do": "Try again.", "printed": null, "moved": \#(moved)}}"#
    }
    #expect(try asked(trouble(false), false).warnings == [when, "Git refused to merge it. Try again."])
    // It doesn't say that nothing has, once your branch did.
    #expect(try asked(trouble(true), false).warnings.first == "It didn't come in at 02:30.")
    #expect(try asked(trouble(true), true).warnings == ["Git refused to merge it again. Try again."])
    #expect(try asked(#""gone""#, false).warnings == [when])
}

@Test func whatsNewSinceYourYesStandsFirst() throws {
    let new = #", "new": [{"path": "b.rs", "lines": {"added": 2, "removed": 0}}]"#
    let since = #", "agreed_at_ms": 95400000, "changed": "commit""#
    let asked = try page(done(since, branch: branch(files: "[]", more: new)))
    #expect(asked.facts.map(\.name) == ["new", "changed", "asked"])
    #expect(fact(asked, "new") == "`b.rs` +2 −0")
    #expect(asked.notes == ["You said yes at 02:30. What's new since then stands first."])
    #expect(asked.warnings.isEmpty, "the note says it")
    // Where it isn't known what's new, that something is.
    #expect(
        try page(done(since, branch: branch())).warnings
            == ["The work on #80 has changed since. This is how it is now."])
    let one = Asks.comesIn().replacing(#""ahead": 4"#, with: #""ahead": 1"#)
    #expect(
        try page(done(branch: branch(one))).notes
            == ["`main` has moved on by 1 commit, which is merged with it first."])
}

@Test func everyFileItChangedIsNamed() throws {
    let file = { (number: Int, both: Bool) in
        #"{"file": {"path": "f\#(number)", "lines": {"added": 84, "removed": 3}}, "both": \#(both)}"#
    }
    let changed = { (files: [String]) in
        fact(try page(done(branch: branch(files: "[\(files.joined(separator: ","))]"))), "changed")
    }
    #expect(
        try changed([file(1, false), file(2, true)])
            == "`f2` +84 −3 · main changed it too\n`f1` +84 −3")
    #expect(
        try changed((1...7).map { file($0, false) })
            == (1...7).map { "`f\($0)` +84 −3" }.joined(separator: "\n"))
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
    let avoids = try page(try #require(Asks.all["term"]?.first))
    #expect(avoids.head == "qa proposes the glossary term `order`, avoiding `purchase`")
}

/// A yes to it is refused then, on the Mac too.
@Test func whatChangedSinceItWasProposedSaysSo() throws {
    let stale = { (kind: String) in
        let ask = try #require(Asks.all[kind]?.first)
        return try page(ask.replacing(#""stale": false"#, with: #""stale": true"#)).warnings
    }
    #expect(try stale("trust").first?.hasPrefix("It changed again since you were asked") == true)
    let tainted = "It's from a run that read content from outside"
    for (kind, says) in [
        ("skill_change", "The file changed since"), ("brief", "A file has its name now"),
        ("term", "The glossary can't take its row now"), ("decision", "A decision has its name now"),
    ] {
        let warnings = try stale(kind)
        #expect(warnings.count == 2 && warnings.first == tainted, "\(kind)")
        #expect(warnings.last?.hasPrefix("\(says): accepting is refused") == true, "\(kind)")
    }
    let empty = #"{"kind": "trust", "path": "a", "change": "changed", "sha256": "x", "diff": []}"#
    #expect(
        try page(empty).warnings
            == ["Forge can't show what changed: read the file before you answer."])
}

/// Between a server's words nothing is Forge's: whether a tool is new stands
/// before them.
@Test func aServersToolsSayWhatTheyTakeAndWhetherTheyreNew() throws {
    let tool = #"{"name": "send", "description": "Sends `it`.\nNow.", "arguments": ["to", "body"], "schema": "{}", "changed": "#
    let asks = { (known: Bool, tools: String) in
        #"{"kind": "mcp_tools", "server": "gmail", "reach": "npx x", "settings": ["env = []"], "known": \#(known), "tools": [\#(tools)]}"#
    }
    let asked = try page(asks(true, "\(tool)true}, \(tool)false}"))
    let says = "send (to, body): Sends `it`. Now."
    #expect(
        asked.box == [
            .exact("npx x"),
            .facts([
                Fact("entry", "env = []", .theirs), Fact("changed", says, .theirs),
                Fact("new", says, .theirs),
            ]),
        ])
    #expect(asked.warnings.first?.hasPrefix("What each tool says it does is the server's") == true)
    #expect(asked.notes.count == 2)
    let server = try page(asks(false, ""))
    #expect(server.warnings.first?.hasPrefix("Its command line or address is the factory's") == true)
    #expect(server.notes.count == 1 && server.notes.first?.hasPrefix("It's new, or its entry") == true)
}

private func fixture(_ kind: String) throws -> ApprovalInfo {
    try Wire.decode(
        ApprovalInfo.self,
        from: Data(Repository.text("crates/forge-proto/tests/phone/v1/ask/\(kind).json").utf8))
}

/// A yes to one makes a project and starts bots, so no phone gives it.
@Test(arguments: ["plan", "project_change", "new_bot", "bot_change"])
func aPlanIsAnsweredOnTheMac(kind: String) throws {
    let asked = AskPage(try fixture(kind), AskPlace(chat: "the factory's chat"), leader, moment)
    #expect(asked.answers == nil && !asked.isOff(.notYet, canSend: false))
    #expect(asked.under(.notYet, canSend: false).isEmpty)
    #expect(asked.onMac?.head == "Answer this on your Mac")
}

@Test func aPlanSaysEachCardAndWhatAYesStarts() throws {
    let asked = AskPage(try fixture("plan"), AskPlace(), leader, moment)
    #expect(asked.head == "lead proposes the project csv-export" && asked.bot == "lead")
    #expect(
        asked.box == [
            .words("Customers export their orders as CSV."),
            .planned(
                "1 · developer · starts", title: "Export endpoint GET /orders.csv",
                text: "Only the owner may call it."),
            .planned("2 · qa after 1 · waits", title: "Check the file in Excel", text: nil),
            .planned(
                "3 · developer · Backlog", title: "A month's orders",
                text: "Let the owner pick the month."),
        ])
    #expect(asked.facts.prefix(3) == [
        Fact("bots", "developer, qa"),
        Fact("in", "shop, `/Users/onur/git/shop`"),
        Fact("starts", "developer on card 1\ntriage by the routine `sort-new` on card 3"),
    ])
    #expect(asked.warnings.isEmpty)
}

@Test func aChangeToAProjectSaysOnlyWhatChanges() throws {
    let asked = AskPage(try fixture("project_change"), AskPlace(), leader, moment)
    #expect(asked.head == "lead proposes a change to the project shop")
    #expect(asked.box.count == 1)
    #expect(asked.facts.first == Fact("bots", "developer, qa\nwere developer"))
    #expect(asked.warnings.first?.hasPrefix("lead had read something from outside") == true)
}

@Test func aNewBotSaysAllItMayDoAndIsTold() throws {
    let asked = AskPage(try fixture("new_bot"), AskPlace(), leader, moment)
    #expect(asked.head == "lead proposes a new bot" && asked.bot == "lead")
    #expect(
        asked.box == [
            .planned(
                "new bot · docs", title: "Writes the documentation",
                text: "You write the documentation of shop.\n\nShow what to press, step by step.")
        ])
    #expect(asked.facts.prefix(2) == [
        Fact(
            "rules",
            "may read your files and their history, comment on cards\n"
                + "asks before it changes a file, commits, runs a command or does anything else\n"
                + "never deletes a file or pushes"),
        Fact("starts", "nothing"),
    ])
}

/// A plan says of each bot it makes what a proposal of that bot alone says.
@Test func aPlanSaysTheBotsItMakes() throws {
    let asked = try page(try #require(Asks.all["plan"]?.first))
    #expect(asked.head == "lead proposes the project csv and a new bot")
    #expect(
        asked.box.contains(
            .planned("new bot · docs, called Handbook", title: "Writes it", text: "Step by step.")))
    #expect(
        asked.facts.contains(
            Fact("docs", "may read your files\nasks before it changes one\nnever pushes")))
}

@Test func newInstructionsSayWhatChangesAndWhetherTheyDidSince() throws {
    let again = AskPage(try fixture("bot_change"), AskPlace(), leader, moment)
    #expect(again.head == "lead proposes new instructions for qa" && again.bot == "lead")
    #expect(again.facts.first == Fact("changes", "`bots/qa/system.md`"))
    #expect(again.box.count == 1)
    #expect(again.warnings == ["qa's instructions changed since. This is how they are now."])
    let changed = try page(
        try #require(Asks.all["bot_change"]?.first).replacing(#""changed": false"#, with: #""changed": true"#))
    #expect(changed.warnings.first?.contains("a yes changes nothing") == true)
}

/// What the lead may read is said on the Mac only.
@Test func whetherTheLeadMayReadYourCodeIsForges() throws {
    let info = try Asks.info(try #require(Asks.all["read_code"]?.first), by: "forge")
    let its = AskPage(info, AskPlace(chat: "lead"), leader, moment)
    #expect(its.head == "May lead read your code?" && its.bot == nil && its.place == "~/git/shop")
    #expect(its.facts == [Fact("asked", "02:31")])
    #expect(its.notes.joined().contains("goes to Claude"))
    #expect(its.answers == nil && its.onMac?.head == "Answer this on your Mac")
    #expect(Answering(info).under.joined().contains("later projects too"))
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
