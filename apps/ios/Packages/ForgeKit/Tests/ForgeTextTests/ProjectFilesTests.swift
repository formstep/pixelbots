import ForgeWire
import Foundation
import Testing

@testable import ForgeText

@Test func aProjectsDocumentsAndKeptFilesAreOneListWithoutFactoryKnowledge() throws {
    let documents = try Wire.decode([DocumentInfo].self, from: Data("""
        [
          {"id":1,"kind":"brief","title":"Pinned spec","path":"knowledge/briefs/a.md","pinned":true,"project":"shop"},
          {"id":2,"kind":"design","title":"Design","path":"shop/DESIGN.md","pinned":false,"project":"shop","at_ms":20},
          {"id":3,"kind":"product","title":"Product","path":"shop/PRODUCT.md","pinned":false,"project":"shop"},
          {"id":4,"kind":"glossary","title":"Glossary","path":"knowledge/GLOSSARY.md","pinned":false},
          {"id":5,"kind":"brief","title":"Older spec","path":"knowledge/briefs/old.md","pinned":false},
          {"id":6,"kind":"brief","title":"Other","path":"knowledge/briefs/other.md","pinned":false,"project":"other"}
        ]
        """.utf8))
    let files = try Wire.decode([FileInfo].self, from: Data("""
        [{"number":1,"project":"shop","name":"notes.md","yours":false,
          "newest":{"version":1,"bytes":5,"tainted":false,"at_ms":30}}]
        """.utf8))
    let list = ProjectFiles(project: "shop", files: files, documents: documents)
    #expect(list.entries.map(\.id) == [.document(1), .file(1), .document(2), .document(3)])
    #expect(Knowledge(factory: documents).groups.flatMap(\.documents).map(\.id) == [4, 5])
    #expect(ProjectFiles(project: "quiet", files: files, documents: documents).entries.isEmpty)

    // The daemon clears ownership on deletion; its original id/path stay readable.
    var after = documents
    after[0].project = nil
    #expect(Knowledge(factory: after).groups.flatMap(\.documents).map(\.id).contains(1))
    #expect(!ProjectFiles(project: "shop", files: files, documents: after).entries.map(\.id).contains(.document(1)))
}

@Test func anOlderDaemonNeedsNoProjectField() throws {
    let document = try Wire.decode(DocumentInfo.self, from: Data("""
        {"id":1,"kind":"brief","title":"Spec","path":"knowledge/briefs/old.md","pinned":false}
        """.utf8))
    #expect(document.project == nil)
    #expect(Knowledge(factory: [document]).first?.id == 1)
}
