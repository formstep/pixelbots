import ForgeWire
import Foundation
import Testing

@testable import ForgeText

private let table = """
    # Glossary

    | Not a head yet

    | Term | Meaning | In code |
    |---|:---:|---|
    | Till | Where a shop takes payments. | `till` |
    | Or | One `a \\| b` of two. |  |
    |  | Nobody's meaning. | |
    | order | What's bought at a till. | |

    A | in a sentence is no table.
    """

@Test func aGlossarysTermsAreItsTablesFirstTwoColumns() {
    let glossary = Glossary(table)
    #expect(glossary.terms.map(\.name) == ["Till", "Or", "order"])
    #expect(glossary.terms[1].meaning == "One `a | b` of two.")
    #expect(Glossary("Only a sentence.").terms.isEmpty)
}

@Test func aTermIsFoundByItsNameFirstAndThenByWhatItMeans() {
    let glossary = Glossary(table)
    #expect(glossary.terms(with: "").map(\.name) == ["Or", "order", "Till"])
    #expect(glossary.terms(with: " TILL ").map(\.name) == ["Till", "order"])
    #expect(glossary.terms(with: "nothing like it").isEmpty)
}

@Test func documentsAreGroupedByWhatTheyAreAndAPinnedOneIsThereOnce() throws {
    let one = { (id: Int, kind: String, path: String, pinned: Bool) in
        #"{"id":\#(id),"kind":"\#(kind)","title":"\#(id)","path":"\#(path)","pinned":\#(pinned)}"#
    }
    let json = [
        one(1, "design", "DESIGN.md", false), one(2, "decision", "adr/0001.md", false),
        one(3, "decision", "adr/0002.md", false), one(4, "glossary", "GLOSSARY.md", false),
        one(5, "brief", "specs/a.md", true), one(6, "poem", "poem.md", false),
    ]
    let documents = try Wire.decode(
        [DocumentInfo].self, from: Data("[\(json.joined(separator: ","))]".utf8))
    let knowledge = Knowledge(documents)
    #expect(knowledge.groups.map(\.name) == ["Pinned", "Documents", "Decisions"])
    #expect(knowledge.groups.map { $0.documents.map(\.id) } == [[5], [4, 1, 6], [3, 2]])
    #expect(knowledge.first?.id == 4)
    #expect(Knowledge([]).first == nil)
}

@Test(arguments: [
    ("one\ntwo", "one two"),
    ("- one\n  goes on\n- two", "- one goes on\n- two"),
    ("1. one\n2. two\n2026 was", "1. one\n2. two 2026 was"),
    ("# Head\ntext", "# Head\ntext"),
    ("a break  \nstays", "a break  \nstays"),
    ("a break\\\nstays", "a break\\\nstays"),
    ("text\n\nmore", "text\n\nmore"),
    ("text\n| a | b |\n|---|---|\n| 1 | 2 |", "text\n| a | b |\n|---|---|\n| 1 | 2 |"),
    ("```sh\na\nb\n```\nc\nd", "```sh\na\nb\n```\nc d"),
    ("````\n```\na\nb\n````", "````\n```\na\nb\n````"),
    ("text\n> said", "text\n> said"),
    ("text\n---", "text\n---"),
])
func aWrappedParagraphIsOneLine(text: String, whole: String) {
    #expect(text.unwrapped == whole)
}

private func document(_ id: Int, _ kind: String, _ title: String) throws -> DocumentInfo {
    try Wire.decode(
        DocumentInfo.self,
        from: Data(#"{"id":\#(id),"kind":"\#(kind)","title":"\#(title)","path":"\#(id).md","pinned":false}"#.utf8))
}

@Test func aDecisionsNumberIsApartFromItsName() throws {
    let titled = { (kind: String, title: String) in Titled(try document(1, kind, title)) }
    #expect(try titled("decision", "3. Semicolons in exports").words == "Semicolons in exports")
    #expect(try titled("decision", "ADR 50: The lead").number == "50")
    #expect(try titled("decision", "ADR 50: The lead").words == "The lead")
    #expect(try titled("decision", "30 days are enough").words == "30 days are enough")
    #expect(try titled("brief", "3. A plan").number == nil)
}

@Test func aDocumentIsFoundByItsNameAndTheGlossaryAlwaysStays() throws {
    let all = Knowledge([
        try document(1, "glossary", "Glossary"), try document(2, "design", "Design"),
        try document(3, "decision", "1. One provider"),
    ])
    #expect(all.groups(with: "").count == 2)
    #expect(all.groups(with: "ONE prov").flatMap(\.documents).map(\.id) == [1, 3])
    #expect(all.groups(with: "nothing").flatMap(\.documents).map(\.id) == [1])
}

@Test func aDocumentsOwnNameIsntSaidTwice() {
    #expect("# Product\n\nIt sells.".withoutTitle("Product") == "It sells.")
    #expect("# Other\n\nIt sells.".withoutTitle("Product") == "# Other\n\nIt sells.")
    #expect("It sells.".withoutTitle("Product") == "It sells.")
}
