import AskSamples
import Foundation
import Testing

@testable import ForgeText
@testable import ForgeWire

// What each ask takes in the Mac app, and above all what it doesn't.

private func answering(_ ask: String) throws -> Answering { Answering(try Asks.info(ask)) }

private let command =
    #"{"kind": "command", "line": "cargo test", "asking": ["cargo test"], "cwd": "/shop", "given": []}"#

private func permission(_ keep: String, _ target: String = command) -> String {
    #"{"kind": "permission", "tool": "t", "target": \#(target), "reason": "why", "keep": \#(keep)}"#
}

@Test func aCommandCanBeAllowedOnceKeptDeniedOrChanged() throws {
    let its = try answering(permission(#"{"rules": ["cargo test …"]}"#))
    #expect(its.yes == "Allow once" && its.no == "Deny")
    #expect(its.keeps == .init(rules: ["cargo test …"], bot: "qa", covers: nil))
    #expect(its.edits == .command("cargo test") && its.words == .why(to: "qa"))
}

/// Also of a run that had read something from outside.
@Test(arguments: [#"{"only_once": "it's one"}"#, #"{"rules": []}"#])
func whatNoRuleKeepsIsAllowedOnceOnly(keep: String) throws {
    let its = try answering(permission(keep))
    #expect(its.keeps == nil && its.yes == "Allow once")
}

@Test func onlyACommandCanBeChanged() throws {
    for target in ["file", "card", "comment", "move", "edit", "tool"] {
        for ask in try #require(Asks.all[target]) {
            let its = try answering(ask)
            #expect(its.edits == nil && its.no == "Deny", "\(target)")
            #expect((its.yes == "Allow once") == (try Asks.info(ask).approvalRefusal == nil), "\(target)")
        }
    }
}

/// One rule allows every move of its kind, which is more than the card shown.
@Test func aKeptMoveSaysWhatElseItCovers() throws {
    let rules = #"{"rules": ["board.ready_card"]}"#
    let covers = try answering(permission(rules, Asks.move(to: #""ready""#))).keeps?.covers
    #expect(covers == "It covers every card qa starts or puts in Done later on your own message.")
    let plain = Asks.move(to: #""review""#, starts: "[]", setsOff: "[]")
    #expect(try answering(permission(rules, plain)).keeps == .init(rules: ["board.ready_card"], bot: "qa"))
}

/// No answer covers what isn't shown, not even a no.
@Test(arguments: Asks.all.keys.sorted())
func anAskThatHoldsMoreTakesNone(kind: String) throws {
    for ask in try Asks.withOneMore(kind) {
        let its = try answering(ask)
        #expect(its.isNone && its.keeps == nil && its.edits == nil, "\(ask)")
        #expect(its.under.first?.contains("pixelbots approval show 3") == true)
    }
}

@Test func aKindTheAppDoesntKnowTakesNone() throws {
    #expect(try answering(#"{"kind": "oracle"}"#).isNone)
    #expect(try answering(Asks.permission(#"{"kind": "launch"}"#)).isNone)
}

/// forged refuses a yes to each of these, so none is offered.
@Test func whatChangedSinceTakesNoYes() throws {
    let stale = { (ask: String) in
        ask.replacing(#""stale": false"#, with: #""stale": true"#)
    }
    for kind in ["trust", "skill_change", "brief", "decision", "term"] {
        for ask in try #require(Asks.all[kind]) {
            let complete = ask.replacing(#""more": 2"#, with: #""more": 0"#)
            #expect(try answering(complete).yes != nil, "\(kind)")
            let its = try answering(stale(complete))
            #expect(its.yes == nil && its.no != nil && its.edits == nil, "\(kind)")
        }
    }
    for kind in ["plan", "project_change", "new_bot", "bot_change"] {
        for ask in try #require(Asks.all[kind]) {
            let its = try answering(ask)
            #expect(its.yes == nil && its.no != nil, "\(kind)")
            let fresh = ask.replacing(#""it changed""#, with: "null")
            #expect(try answering(fresh).yes != nil, "\(kind)")
        }
    }
}

@Test func whatIsLeftOutIsSaidByTheAnswers() throws {
    let write = #"{"new": false, "empty": false, "added": 1, "removed": 0, "diff": [], "more": 12}"#
    let file = #"{"kind": "file", "op": "write", "path": "a", "write": \#(write)}"#
    let info = try Asks.info(Asks.permission(file))
    #expect(Answering(info).yes == nil && Answering(info).keeps == nil)
    #expect(info.approvalRefusal?.hasPrefix("12 more changed lines aren't shown here.") == true)
}

@Test func aFinishedCardTakesAYesOnlyWithAPlaceForIt() throws {
    let its = try answering(Asks.done())
    #expect(its.yes == "Yes, it's done" && its.no == nil)
    #expect(its.words == .missing(bot: "developer", again: false))
    for way in [Asks.comesIn(gone: true), Asks.comesIn(unlinked: true)] {
        let none = try answering(Asks.done(branch: Asks.branch(way)))
        #expect(none.yes == nil && none.words != nil && !none.under.isEmpty)
    }
    let again = try answering(Asks.done(missed: Asks.missed(#""gone""#, again: true)))
    #expect(again.yes == "Try again" && again.words == .missing(bot: "developer", again: true))
    // Nobody would get your words.
    let alone = Asks.done().replacing(#""works_on": "developer""#, with: #""works_on": null"#)
    #expect(try answering(alone).words == nil)
}

@Test func aQuestionIsAnsweredWithAChoiceOrYourWords() throws {
    let its = try answering(try #require(Asks.all["question"]?.first))
    #expect(its.choices == ["a"] && its.words == .answer(to: "qa"))
    #expect(its.yes == nil && its.no == nil)
}

@Test(arguments: [
    ("budget", "Go on with 150", "Stop the run"), ("gate", "Pass it", "Stop it there"),
    ("run_start", "Start it", "Start nothing"), ("mention", "Seen", "Dismiss it"),
    ("trust", "Trust the change", "Keep the old version"), ("proposal", "Accept it", "Reject it"),
    ("brief", "Accept it", "Reject it"), ("read_code", "Yes", "Not now"),
])
func theOthersAreYesOrNo(kind: String, yes: String, no: String) throws {
    let complete = try #require(Asks.all[kind]?.first).replacing(#""more": 2"#, with: #""more": 0"#)
    let its = try answering(complete)
    #expect(its.yes == yes && its.no == no && its.words == nil && its.keeps == nil)
}
