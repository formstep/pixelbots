import ForgeDemo
import ForgeText
import ForgeWire
import Foundation
import Testing

@testable import ForgeStore

@MainActor
@Suite struct ShelfTests {
    @Test func theMacAppReadsDocumentsFilesAndMemories() async throws {
        let store = FactoryStore(id: "acme", link: DemoLink(), clock: .demo())
        store.show([
            .documents, .document(1), .files(project: "shop"), .memories(of: "backend-developer"), .memories(of: "lead"),
            .about("backend-developer"), .about("lead"),
            .file(project: "shop", name: "refunds-explained.md", version: nil),
            .file(project: "shop", name: "refunds-explained.md", version: 1),
        ])
        await store.settled()
        let shelf = store.shelf
        #expect(shelf.documents.value?.count == 7)
        let glossary = try #require(shelf[document: 1].value)
        #expect(Glossary(glossary.text).terms.count == 10)
        #expect(shelf[files: "shop"].value?.map(\.number) == [9, 8, 6, 3])
        let old = FileParams(
            factory: "acme", project: "shop", name: "refunds-explained.md", version: 1)
        var newest = old
        newest.version = nil
        #expect(shelf[file: old].value?.shown.version == 1)
        #expect(shelf[file: newest].value?.shown.version == 2)
        #expect(shelf[file: old].value?.text != shelf[file: newest].value?.text)
        #expect(shelf[memories: "backend-developer"].value?.memories.count == 4)
        #expect(shelf[memories: "lead"].value?.memories.isEmpty == true)
        let about = try #require(shelf[about: "backend-developer"].value)
        #expect(about.skills.map { $0.text != nil } == [true, true, false])
        #expect(about.rules.filter(\.byYou).map(\.what) == ["npm run lint"])
        #expect(about.rules.first { $0.what == "push" }?.mode == .known(.ask))
        #expect(shelf[about: "lead"].value?.told == "")
    }

    @Test func theMacAppReadsWhatTheBotsWorkCameTo() async throws {
        let store = FactoryStore(id: "acme", link: DemoLink(), clock: .demo())
        store.show([.results, .picture(ofCard: 97, .before), .picture(ofCard: 75, .after)])
        await store.settled()
        let results = try #require(store.shelf.results.value)
        #expect(results.map(\.card) == [80, 97, 75])
        #expect(results[1].has(.before) && results[1].has(.after) && !results[2].has(.after))
        #expect(results[2].tried.map(\.worked) == [true, false])
        let before = ResultPictureParams(factory: "acme", card: 97, side: .before)
        #expect(store.shelf[picture: before].value?.data.starts(with: [0x89, 0x50, 0x4E, 0x47]) == true)
        let none = ResultPictureParams(factory: "acme", card: 75, side: .after)
        #expect(store.shelf[picture: none].value == nil && store.shelf[picture: none].problem != nil)
    }

    /// The one before of a result that has none now would stand beside the
    /// wrong one of after.
    @Test func aPictureGoesWithTheResultItWasOf() throws {
        func result(_ sides: String) throws -> Loaded<[ResultInfo]> {
            let json = """
                [{ "card": 97, "title": "", "project": "shop", "bot": "qa", "run": 1, "words": "",
                   "tried": [], "tainted": false, "at_ms": 1, "pictures": [\(sides)] }]
                """
            return Loaded(value: try Wire.decode([ResultInfo].self, from: Data(json.utf8)))
        }
        func picture(_ side: PictureSide) -> ResultPictureParams {
            ResultPictureParams(factory: "acme", card: 97, side: side)
        }
        var shelf = Shelf()
        shelf.results = try result(#""before", "after""#)
        let bytes = try Wire.decode(
            PictureData.self, from: Data(#"{ "mime_type": "image/png", "data": "" }"#.utf8))
        for side in PictureSide.allCases {
            shelf[picture: picture(side)] = Loaded(value: bytes)
        }
        shelf.results = try result(#""after""#)
        #expect(shelf[picture: picture(.before)].value == nil)
        #expect(shelf[picture: picture(.after)].value != nil)
        shelf.results = Loaded(value: [])
        #expect(shelf[picture: picture(.after)].value == nil)
    }

    @Test func whatYouSetIsReadAgain() async throws {
        let store = FactoryStore(id: "acme", link: DemoLink(), clock: .demo())
        #expect(await store.set(botsAtOnce: 4) == nil)
        #expect(await store.set(goesOnAfterLimit: true) == nil)
        #expect(await store.set("nightly-e2e", isOn: false) == nil)
        #expect(await store.set(routinesPaused: true) == nil)
        await store.settled()
        #expect(store.shelf.atOnce.value?.most == 10)
        #expect(store.shelf.settings.value?.goOnAfterLimit == true)
        #expect(store.routines.value?.routines.first?.when == "every day at 17:45")
    }

    private static let snapshot = try! Wire.decode(
        SnapshotInfo.self,
        from: Data(
            #"{"id":3,"kind":"clean","command":"git clean -fd","repo":"/s","branch":null,"run":null,"created_at_ms":1,"restored":false}"#.utf8))

    private static func card(version: Int?) throws -> CardInfo {
        let its = version.map { #","version":\#($0)"# } ?? ""
        return try Wire.decode(
            CardInfo.self,
            from: Data(#"{"number":61,"column":"ready","title":"x","priority":"normal","updated_at_ms":1\#(its)}"#.utf8))
    }

    /// Without the version you saw, a change of another could be lost.
    @Test func aCardsWayIsSetOnlyOnTheOneYouSaw() async throws {
        let store = FactoryStore(id: "acme", link: DemoLink(), clock: .demo())
        #expect(await store.set(try Self.card(version: nil), workflow: "bug-fix") != nil)
        #expect(await store.set(try Self.card(version: 3), workflow: "bug-fix") == nil)
        #expect(!CardWay.canChoose(try Self.card(version: nil)))
        #expect(CardWay.canChoose(try Self.card(version: 3)))
        for (way, wire) in [("bug-fix", #"{"to":"bug-fix"}"#), (nil, #""clear""#)] {
            let its = CardWorkflowParams(factory: "acme", number: 61, version: 3, workflow: way)
            #expect(String(decoding: try Wire.encode(its), as: UTF8.self).contains(#""workflow":\#(wire)"#))
        }
    }

    /// Results are allowed by #329; every Mac-only read and change stays refused.
    @Test func overAPhonesLinkMacOnlyReadsAndChangesStayRefused() async {
        let link = FakeLink()
        let store = FactoryStore(id: "acme", link: link, clock: .demo())
        store.show([
            .documents, .files(project: "shop"), .memories(of: "backend-developer"), .about("backend-developer"), .snapshots, .workflows, .checks,
            .status, .results, .picture(ofCard: 97, .after),
        ])
        await store.settled()
        _ = await store.set(botsAtOnce: 9)
        _ = await store.set(routinesPaused: true)
        #expect(await store.putBack(Self.snapshot) != nil)
        #expect(await store.set(try! Self.card(version: 3), workflow: nil) != nil)
        #expect(link.asked().sorted() == ["result.list acme", "result.picture acme"])
        #expect(store.shelf.documents.value == nil && store.shelf.documents.problem != nil)
    }
}
