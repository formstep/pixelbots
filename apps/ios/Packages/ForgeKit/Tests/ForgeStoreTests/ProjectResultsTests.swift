import ForgeDemo
import ForgeWire
import Testing
@testable import ForgeStore

@MainActor @Suite struct ProjectResultsTests {
    @Test func aPhonePagesOnlyResultsAndAFailedPageIsNotEmpty() async throws {
        let link = FakeLink()
        let store = FactoryStore(id: "acme", link: link, clock: .demo())
        let cursor = ResultCursor(atMs: 20, card: 83)
        link.answer(.resultList, #"{"results":[],"total":9}"#)
        store.show([.projectResults("shop", before: cursor)])
        await store.settled()
        let params = try Wire.decode(ResultsParams.self, from: #require(link.last(.resultList)))
        #expect(params.factory == "acme" && params.project == "shop" && params.before == cursor)
        #expect(link.asked() == ["result.list acme shop"])
        link.answer(.resultList, "[]")
        store.retry([.projectResults("shop", before: nil)])
        await store.settled()
        #expect(store.shelf[results: "shop", before: nil].value == nil)
        #expect(store.shelf[results: "shop", before: nil].problem != nil)
        #expect(store.shelf[results: "shop", before: cursor].value?.total == 9)
    }

    @Test func projectPagesAreScopedAndHaveATrueTotal() async throws {
        let store = FactoryStore(id: "acme", link: DemoLink(), clock: .demo())
        store.show([.projectResults("shop", before: nil), .projectResults("checkout", before: nil)])
        await store.settled()
        let shop = try #require(store.shelf[results: "shop", before: nil].value)
        #expect(shop.results.allSatisfy { $0.project == "shop" })
        #expect(shop.total == shop.results.count)
        #expect(shop.next == nil)
        let checkout = try #require(store.shelf[results: "checkout", before: nil].value)
        #expect(checkout.results.allSatisfy { $0.project == "checkout" })
        let last = try #require(shop.results.last)
        store.want(.projectResults("shop", before: ResultCursor(atMs: last.atMs, card: last.card)))
        await store.settled()
        let tail = try #require(store.shelf[results: "shop", before: ResultCursor(atMs: last.atMs, card: last.card)].value)
        #expect(tail.results.isEmpty)
        #expect(tail.total == shop.total)
    }
}
