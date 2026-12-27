import ForgeWire
import Repository
import Testing

@testable import ForgeText

// What Rust's tests wrote of the Mac's functions, given to their ports
// (docs/spec-ios.md §8.9).

@Test func whatHidesIsMarkedAsTheMacMarksIt() throws {
    struct Case: Decodable {
        var text, one, many, in_a_line: String
    }
    let cases = try Repository.json([Case].self, "crates/forge-core/tests/phone/marked.json")
    #expect(cases.count > 40)
    let scalars = { (text: String) in Array(text.unicodeScalars) }
    for given in cases {
        // By scalars: Swift's == takes some different texts as equal.
        #expect(scalars(marked(given.text, .one)) == scalars(given.one))
        #expect(scalars(marked(given.text, .many)) == scalars(given.many))
        #expect(scalars(inALine(given.text)) == scalars(given.in_a_line))
    }
}
