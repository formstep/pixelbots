import Foundation
import Testing

@testable import ForgeText
@testable import ForgeWire

private func deletion(_ name: String, cards: Int, open: Int, files: Int) throws -> Deletion {
    let json = #"{"name":"\#(name)","cards":\#(cards),"open":\#(open),"files":\#(files)}"#
    return .project(try Wire.decode(ProjectDeletion.self, from: Data(json.utf8)))
}

@Test func whatGoesWithAProjectIsSaidInNumbers() throws {
    let its = try deletion("shop", cards: 12, open: 3, files: 2)
    #expect(its.title == "Delete shop?")
    #expect(
        its.words
            == "This can't be undone. 12 cards (3 open), 2 files, its chat and its memories go. So do Pixelbots’ older "
            + "backups of this factory, with all its projects; a new one is made without this project. "
            + "The folder on this Mac, its branches and the bots stay.")
    let few = try deletion("a\u{202E}b", cards: 1, open: 0, files: 1)
    #expect(few.title == "Delete a⟨U+202E⟩b?")
    #expect(few.words.contains(" 1 card, 1 file, "))
}

@Test func aRefusalIsntSomethingThatFailed() {
    let refused = Deletion.refused(.project("a\u{202E}b"), why: "not\nnow")
    #expect(refused.title == "Can't delete a⟨U+202E⟩b" && refused.words == "not now")
    let failed = Deletion.failed("not\nnow")
    #expect(failed.title == "That didn't work" && failed.words == "not now")
}

@Test func withoutAnAnswerNeitherIsClaimed() {
    let unknown = Deletion.unknown(.project("a\u{202E}b"))
    #expect(unknown.title == "Not known yet")
    #expect(
        unknown.words
            == "Pixelbots didn't answer, so a⟨U+202E⟩b may be deleted or not. "
            + "If it's still in the list in a few minutes, try again.")
}

private func whyItStays(_ data: String, _ it: Deletable = .project("shop")) throws -> String? {
    let json = #"{"code":4,"message":"end it with `pixelbots run cancel 12`","data":\#(data)}"#
    return try Wire.decode(RpcError.self, from: Data(json.utf8)).whyItStays(it)
}

@Test(arguments: [
    (#"{"in_the_way":"main"}"#, "It's the main project, which takes the work that names no other."),
    (#"{"in_the_way":"run","number":12}"#, "A bot still works in it. Let it end first, or stop it."),
    (#"{"in_the_way":"workflow","number":7}"#, "A workflow still goes on in it. Let it end first."),
    (
        #"{"in_the_way":"comes_in","card":80}"#,
        "The work of card #80 is coming in. Let that end first, or take your yes back on the card."
    ),
    (
        #"{"in_the_way":"asks","id":3}"#,
        "Something in it waits for your answer. Give it first, under \"Waiting for you\"."
    ),
    (
        #"{"in_the_way":"uncommitted","card":80}"#,
        "Card #80 has work that can't be committed, and it would be lost. The card says why. "
            + "Ask its bot there to put that right, then try again."
    ),
])
func whyAProjectStaysNamesNoCommand(_ data: String, _ words: String) throws {
    #expect(try whyItStays(data) == words)
}

/// Then forged's own words are shown, and nothing is guessed.
@Test(arguments: [
    "null", "{}", #"{"in_the_way":"moon"}"#, #"{"in_the_way":"comes_in"}"#,
    #"{"in_the_way":"uncommitted"}"#, "[1]",
])
func aReasonThatIsntKnownIsLeftToForged(_ data: String) throws {
    #expect(try whyItStays(data) == nil)
    #expect(try whyItStays(data, .bot("qa")) == nil)
}

@Test func everyBlockingReferenceIsGroupedWithWholeNames() throws {
    let data =
        #"{"in_the_way":"references","references":{"routines":["nightly","after-commit"],"workflows":["release","fix"],"policies":["review-limits"]}}"#
    let expected =
        "Ask a bot to change these so they no longer name reviewer:\n\n"
        + "Routines: nightly, after-commit\nWorkflows: release, fix\nPolicy: review-limits"
    #expect(try whyItStays(data, .bot("reviewer")) == expected)
    #expect(try whyItStays(data) == nil)
    let references = RpcError.References(
        routines: ["nightly", "after-commit"],
        workflows: ["release", "fix"], policies: ["review-limits"])
    let refusal = Deletion.referenced("reviewer", references)
    #expect(refusal.title == "Can't delete reviewer" && refusal.goes == nil)
    #expect(refusal.words == expected, "generated group breaks are kept")
    let oneGroup = Deletion.referenced(
        "qa", .init(routines: [], workflows: ["long-workflow-name"], policies: []))
    #expect(
        oneGroup.words
            == "Ask a bot to change these so they no longer name qa:\n\nWorkflow: long-workflow-name")
    let hidden = Deletion.referenced(
        "qa", .init(routines: ["a\u{202E}b"], workflows: [], policies: []))
    #expect(hidden.words.hasSuffix("Routine: a⟨U+202E⟩b"))
    #expect(try whyItStays(#"{"in_the_way":"references"}"#, .bot("qa")) == nil)
}

// MARK: A bot

private func deletion(
    of bot: String = "reviewer", committed: Bool = true, uncommitted: Bool = false, memories: Int = 0,
    backups: Bool = false, cards: Int = 0, projects: [String] = []
) -> Deletion {
    .bot(
        BotDeletion(
            bot: bot, folder: "bots/\(bot)", committed: committed, uncommitted: uncommitted,
            memories: memories,
            backups: backups, cards: cards, projects: projects))
}

@Test func whatGoesWithABotAndWhatGoesOnWithoutItIsSaid() {
    let its = deletion(
        uncommitted: true, memories: 12, backups: true, cards: 3, projects: ["forge", "web", "birddog"])
    #expect(its.title == "Delete reviewer?" && its.goes == .bot("reviewer"))
    #expect(
        its.words
            == "This can't be undone. Its 12 memories go, and Pixelbots’ older backups of this factory with them; "
            + "a new one is made without them. Its folder, bots/reviewer, goes; what was committed of it stays in "
            + "Git. Changes in it that aren't committed are lost.\n"
            + "Its 3 open cards stay, with no bot on them. The projects forge, web and birddog go on without it. "
            + "What it said and did stays.")
}

@Test func whatABotHasntIsntSaid() {
    #expect(
        deletion(of: "a\u{202E}b", committed: false).words
            == "This can't be undone. Its folder, bots/a⟨U+202E⟩b, goes.\nWhat it said and did stays.")
    let one = deletion(memories: 1, backups: true, cards: 1, projects: ["shop"]).words
    #expect(one.contains(" Its memory goes, and Pixelbots’ older backups of this factory with it; "))
    #expect(
        one.contains("\nIts open card stays, with no bot on it. The project shop goes on without it. "))
    #expect(deletion(backups: true).words.contains(" What's left of its memories goes, and "))
}

@Test(arguments: [
    (#"{"in_the_way":"lead"}"#, "It leads the factory. Make another bot the lead first."),
    (#"{"in_the_way":"run","number":12}"#, "It's still at work. Let it end first, or stop it."),
    (
        #"{"in_the_way":"workflow","number":7}"#,
        "A workflow that needs it still goes on. Let it end first."
    ),
    (
        #"{"in_the_way":"asks","id":3}"#,
        "Something of its waits for your answer. Give it first, under \"Waiting for you\"."
    ),
    (
        #"{"in_the_way":"routine","name":"nightly"}"#,
        "The routine nightly names it. Ask a bot to change that first."
    ),
    (
        #"{"in_the_way":"workflow_file","name":"build"}"#,
        "The workflow build needs it. Ask a bot to change that first."
    ),
    (
        #"{"in_the_way":"policy","name":"caps"}"#,
        "The policy caps names it. Ask a bot to change that first."
    ),
])
func whyABotStaysNamesNoCommand(_ data: String, _ words: String) throws {
    #expect(try whyItStays(data, .bot("qa")) == words)
}
