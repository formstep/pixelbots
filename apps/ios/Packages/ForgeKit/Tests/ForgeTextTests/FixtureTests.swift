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

private struct SparksFixture: Decodable {
    struct Bot: Decodable {
        var bot, center: String
        var hue: Int
    }
    var teams: [[Bot]]
    var spin: [String]

    static func read() throws -> SparksFixture {
        try Repository.json(SparksFixture.self, "crates/forge/tests/phone/sparks.json")
    }
}

@Test func eachBotHasTheSparkAndHueItHasOnTheMac() throws {
    let fixture = try SparksFixture.read()
    #expect(fixture.teams.count == 5)
    for team in fixture.teams {
        let sparks = Sparks(bots: team.map(\.bot))
        for bot in team {
            let look = try #require(sparks[bot.bot])
            #expect(String(look.center) == bot.center, "\(bot.bot)")
            #expect(look.hue.rawValue == bot.hue, "\(bot.bot)")
        }
        #expect(sparks["ghost"] == nil)
    }
    #expect(Sparks.spin.map { String($0) } == fixture.spin)
}
