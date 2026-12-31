import CryptoKit
import ForgeWire
import Foundation
import Testing

@testable import ForgeStore

/// A phone never receives result.shown. Its lifecycle events and the clock
/// must be enough to revisit Results and to read a replaced Done preview.
@MainActor
@Suite struct ResultsFreshnessTests {
    private let result = """
        [{"card":83,"title":"Export","project":"shop","bot":"developer","run":1,
          "words":"Opens","tried":[],"tainted":false,"at_ms":1,"pictures":["after"]}]
        """
    private let picture = ResultPictureParams(factory: "acme", card: 83, side: .after)

    private func preview(_ byte: UInt8, in world: World) throws {
        let bytes = Data([byte])
        let hash = SHA256.hash(data: bytes).map { String(format: "%02x", $0) }.joined()
        let json = try JSONSerialization.data(withJSONObject: [
            "mime_type": "image/png", "offset": 0, "total": 1, "sha256": hash,
            "data": bytes.base64EncodedString(),
        ])
        world.link.answer(.resultPicture, String(decoding: json, as: UTF8.self))
    }

    @Test func aPhoneMayReadResultsAndResultPictures() async throws {
        let world = try await World.open()
        let store = try world.acme
        #expect(!store.isHere)
        world.link.answer(.resultList, result)
        try preview(7, in: world)
        store.show([.results, .picture(ofCard: 83, .after)])
        await store.settled()
        #expect(world.link.asked().sorted() == ["result.list acme", "result.picture acme"])
        #expect(store.shelf.results.value?.map(\.card) == [83])
        #expect(store.shelf[picture: picture].value?.data == Data([7]))
        let asked = try Wire.decode(PhoneResultPictureParams.self, from: #require(world.link.last(.resultPicture)))
        #expect(asked.factory == "acme" && asked.card == 83 && asked.side == .after)
        #expect(asked.offset == 0 && asked.sha256 == nil)
    }

    @Test(arguments: [("card.moved", "card:83"), ("approval.resolved", "approval:7"), ("run.completed", "run:1")])
    func resultsOpenedBeforeDoneAreReadAgainAfterIt(_ kind: String, _ subject: String) async throws {
        let world = try await World.open()
        let store = try world.acme
        #expect(!store.isHere)
        world.link.answer(.resultList, "[]")
        store.show([.results])
        await store.settled()
        #expect(store.shelf.results.value?.isEmpty == true)
        store.show([])
        world.link.answer(.resultList, result)
        _ = try await world.happen(kind, subject)
        store.show([.results])
        await store.settled()
        #expect(store.shelf.results.value?.map(\.card) == [83])
    }

    @Test(arguments: [("card.updated", "card:83"), ("approval.requested", "approval:8"), ("run.completed", "run:2")])
    func aLaterDoneAskDoesNotReuseAnEarlierPreview(_ kind: String, _ subject: String) async throws {
        let world = try await World.open()
        let store = try world.acme
        try preview(7, in: world)
        store.show([.picture(ofCard: 83, .after)])
        await store.settled()
        #expect(store.shelf[picture: picture].value?.data == Data([7]))
        store.show([])
        try preview(8, in: world)
        _ = try await world.happen(kind, subject)
        store.show([.picture(ofCard: 83, .after)])
        await store.settled()
        #expect(store.shelf[picture: picture].value?.data == Data([8]))
    }

    @Test func anEventWhileAHiddenPreviewIsLoadingQueuesAFreshRead() async throws {
        let world = try await World.open()
        let store = try world.acme
        try preview(7, in: world)
        world.link.hold(.resultPicture)
        store.show([.picture(ofCard: 83, .after)])
        try await world.until { world.link.isHolding }
        store.show([])
        store.take(EventRecord(seq: 901, factory: "acme", kind: "approval.requested", subject: "approval:8"), isShown: false)
        world.link.letGo()
        await store.settled()
        #expect(world.link.asked().filter { $0 == "result.picture acme" }.count == 2)
    }

    @Test func aPreviewReplacementWithoutAnEventIsReadAfterAMinute() async throws {
        let world = try await World.open()
        let store = try world.acme
        try preview(7, in: world)
        let needs: Set<Need> = [.picture(ofCard: 83, .after)]
        store.show(needs)
        await store.settled()
        #expect(store.shelf[picture: picture].value?.data == Data([7]))
        try preview(8, in: world)
        world.pass(60)
        store.show(needs)
        await store.settled()
        #expect(store.shelf[picture: picture].value?.data == Data([8]))
    }

    @Test func replacementsWithoutAPhoneEventExpireAfterAMinute() async throws {
        let world = try await World.open()
        let store = try world.acme
        world.link.answer(.resultList, result)
        try preview(7, in: world)
        let needs: Set<Need> = [.results, .picture(ofCard: 83, .after)]
        store.show(needs)
        await store.settled()
        _ = world.link.asked()
        world.link.answer(.resultList, "[]")
        try preview(8, in: world)
        world.pass(59)
        store.show(needs)
        await store.settled()
        #expect(world.link.asked().isEmpty)
        world.pass(1)
        store.show(needs)
        await store.settled()
        let asked = world.link.asked()
        #expect(asked.contains("result.list acme"))
        #expect(asked.contains("result.picture acme"))
        #expect(store.shelf.results.value?.isEmpty == true)
    }
}
