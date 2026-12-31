import ForgeDemo
import ForgeText
import ForgeWire
import Testing

@testable import ForgeStore

@MainActor
@Suite struct ShelfTests {
    @Test func theMacAppReadsDocumentsFilesAndMemories() async throws {
        let store = FactoryStore(id: "acme", link: DemoLink(), clock: .demo())
        store.show([
            .documents, .document(1), .files(project: "shop"), .memories(of: "developer"), .memories(of: "lead"),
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
        #expect(shelf[memories: "developer"].value?.memories.count == 4)
        #expect(shelf[memories: "lead"].value?.memories.isEmpty == true)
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

    /// A phone's link has no way to ask for them, so nothing goes out.
    @Test func overAPhonesLinkNothingIsAsked() async {
        let link = FakeLink()
        let store = FactoryStore(id: "acme", link: link, clock: .demo())
        store.show([.documents, .files(project: "shop"), .memories(of: "developer")])
        await store.settled()
        _ = await store.set(botsAtOnce: 9)
        _ = await store.set(routinesPaused: true)
        #expect(link.asked() == [])
        #expect(store.shelf.documents.value == nil && store.shelf.documents.problem != nil)
    }
}
