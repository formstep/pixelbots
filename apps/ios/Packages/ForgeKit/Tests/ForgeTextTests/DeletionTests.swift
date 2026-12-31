import ForgeWire
import Foundation
import Testing

@testable import ForgeText

private func deletion(_ name: String, cards: Int, open: Int, files: Int) throws -> Deletion {
    let json = #"{"name":"\#(name)","cards":\#(cards),"open":\#(open),"files":\#(files)}"#
    return .goes(try Wire.decode(ProjectDeletion.self, from: Data(json.utf8)))
}

@Test func whatGoesWithAProjectIsSaidInNumbers() throws {
    let its = try deletion("shop", cards: 12, open: 3, files: 2)
    #expect(its.title == "Delete shop?")
    #expect(
        its.words
            == "This can't be undone. 12 cards (3 open), 2 files, its chat and its memories go. So do Forge's older "
            + "backups of this factory, with all its projects; a new one is made without this project. "
            + "The folder on this Mac, its branches and the bots stay.")
    let few = try deletion("a\u{202E}b", cards: 1, open: 0, files: 1)
    #expect(few.title == "Delete a⟨U+202E⟩b?")
    #expect(few.words.contains(" 1 card, 1 file, "))
}

@Test func aRefusalIsntSomethingThatFailed() {
    let refused = Deletion.refused(project: "a\u{202E}b", why: "not\nnow")
    #expect(refused.title == "Can't delete a⟨U+202E⟩b" && refused.words == "not now")
    let failed = Deletion.failed("not\nnow")
    #expect(failed.title == "That didn't work" && failed.words == "not now")
}

@Test func withoutAnAnswerNeitherIsClaimed() {
    let unknown = Deletion.unknown(project: "a\u{202E}b")
    #expect(unknown.title == "Not known yet")
    #expect(
        unknown.words
            == "Forge didn't answer, so a⟨U+202E⟩b may be deleted or not. "
            + "If it's still in the list in a few minutes, try again.")
}

private func whyItStays(_ data: String) throws -> String? {
    let json = #"{"code":4,"message":"end it with `forge run cancel 12`","data":\#(data)}"#
    return try Wire.decode(RpcError.self, from: Data(json.utf8)).whyAProjectStays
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
@Test(arguments: ["null", "{}", #"{"in_the_way":"moon"}"#, #"{"in_the_way":"comes_in"}"#, #"{"in_the_way":"uncommitted"}"#, "[1]"])
func aReasonThatIsntKnownIsLeftToForged(_ data: String) throws {
    #expect(try whyItStays(data) == nil)
}
