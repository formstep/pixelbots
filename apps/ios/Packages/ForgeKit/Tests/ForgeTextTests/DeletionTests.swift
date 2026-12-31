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
    #expect(its.words.hasPrefix("This can't be undone. 12 cards (3 open), 2 files, its chat and its memories go"))
    #expect(its.words.hasSuffix("The folder on this Mac, its branches and the bots stay."))
    let few = try deletion("a\u{202E}b", cards: 1, open: 0, files: 1)
    #expect(few.title == "Delete a⟨U+202E⟩b?")
    #expect(few.words.contains(" 1 card, 1 file, "))
}

@Test func whyAProjectStaysIsInForgedsWords() {
    let its = Deletion.refused("`shop` can't be deleted yet:\nask #3 waits for your answer")
    #expect(its.words == "`shop` can't be deleted yet: ask #3 waits for your answer")
    #expect(its.title == "That didn't work")
}
