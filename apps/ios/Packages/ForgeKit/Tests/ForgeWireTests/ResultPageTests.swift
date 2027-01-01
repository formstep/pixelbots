import Foundation
import Testing

@testable import ForgeWire

@Suite struct ResultPageTests {
    @Test func projectParamsCarryTheExclusiveCursorAndLegacyParamsStayUnchanged() throws {
        let legacy = ResultsParams(factory: "acme", limit: 20)
        let legacyJSON = try #require(JSONSerialization.jsonObject(with: Wire.encode(legacy)) as? NSDictionary)
        #expect(legacyJSON == ["factory": "acme", "limit": 20] as NSDictionary)
        let cursor = ResultCursor(atMs: 7, card: 83)
        let params = ResultsParams(factory: "acme", limit: 73, project: "shop", before: cursor)
        let json = try #require(JSONSerialization.jsonObject(with: Wire.encode(params)) as? NSDictionary)
        #expect(json == ["factory": "acme", "limit": 73, "project": "shop",
                         "before": ["at_ms": 7, "card": 83]] as NSDictionary)
        #expect(try Wire.decode(ResultsParams.self, from: Wire.encode(params)) == params)
    }

    @Test func resultsReadAcceptanceWhenPresentAndLeaveLegacyPreviewsAlone() throws {
        for (field, expected) in [("", nil as Int?), (",\"done_at_ms\":null", nil),
                                  (",\"done_at_ms\":11", 11)] {
            let json = """
                {"card":83,"title":"Export","project":"shop","bot":"developer",
                 "run":151,"words":"Opens in Excel","tried":[],"tainted":false,"at_ms":7,
                 "pictures":["after"]\(field)}
                """
            let result = try Wire.decode(ResultInfo.self, from: Data(json.utf8))
            #expect(result.doneAtMs == expected)
            #expect(result.atMs == 7)
        }
    }

    @Test func aPageReadsTheTrueTotalAndNextPlaceNotJustItsLength() throws {
        let json = """
            {"results":[{"card":83,"title":"Export","project":"shop","bot":"developer",
             "run":151,"words":"Opens in Excel","tried":[],"tainted":false,"at_ms":7,
             "pictures":["after"]}],"total":205,"next":{"at_ms":7,"card":83}}
            """
        let page = try Wire.decode(ResultPage.self, from: Data(json.utf8))
        #expect(page.total == 205)
        #expect(page.results.map(\.card) == [83])
        #expect(page.results[0].has(.after))
        #expect(page.next == ResultCursor(atMs: 7, card: 83))
        let empty = try Wire.decode(ResultPage.self, from: Data(#"{"results":[],"total":205,"next":null}"#.utf8))
        #expect(empty.results.isEmpty && empty.total == 205 && empty.next == nil)
    }
}
