import ForgeWire
import Foundation
import Testing

@testable import ForgeStore

struct ResultLookupTests {
    private func result(_ card: Int, at: Int) throws -> ResultInfo {
        try Wire.decode(ResultInfo.self, from: Data("""
        {"card":\(card),"title":"Work","project":"shop","bot":"qa","run":\(at),
         "words":"Result \(at)","tried":[],"tainted":false,"at_ms":\(at),"pictures":[]}
        """.utf8))
    }

    private func page(_ rows: [ResultInfo]) throws -> ResultPage {
        // ResultInfo is deliberately decode-only on the wire.
        let json = rows.map { """
        {"card":\($0.card),"title":"Work","project":"shop","bot":"qa","run":\($0.run),
         "words":"\($0.words)","tried":[],"tainted":false,"at_ms":\($0.atMs),"pictures":[]}
        """ }.joined(separator: ",")
        return try Wire.decode(ResultPage.self, from: Data("{\"results\":[\(json)],\"total\":\(rows.count)}".utf8))
    }

    @Test func lookupFindsLoadedPagesAndChoosesTheLatestReplacement() throws {
        var shelf = Shelf()
        let older = try result(80, at: 1)
        let newer = try result(80, at: 3)
        shelf.results = Loaded(value: [try result(97, at: 4)])
        shelf[results: "shop", before: ResultCursor(atMs: 2, card: 81)] = Loaded(value: try page([older]))
        #expect(shelf.result(ofCard: 80) == older)
        shelf[results: "shop", before: nil] = Loaded(value: try page([newer]))
        #expect(shelf.result(ofCard: 80) == newer)
        shelf.results = Loaded(value: [try result(80, at: 2)])
        #expect(shelf.result(ofCard: 80) == newer, "a stale newest window cannot hide a newer page replacement")
        shelf.results = Loaded(value: [try result(80, at: 5)])
        #expect(shelf.result(ofCard: 80)?.atMs == 5)
        #expect(shelf.result(ofCard: 123) == nil)
        shelf.forget(project: "shop")
        #expect(shelf.result(ofCard: 80) == nil)
    }
}
