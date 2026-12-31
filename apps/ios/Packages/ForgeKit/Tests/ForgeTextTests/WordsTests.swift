import Foundation
import Testing

@testable import ForgeText
@testable import ForgeWire

private typealias Row = (word: String, mark: Standing.Mark?, tone: Standing.Tone)

private func matches(_ standing: Standing?, _ row: Row) -> Bool {
    standing?.word == row.word && standing?.mark == row.mark && standing?.tone == row.tone
}

/// docs/spec-ios.md §4.9, row by row.
@Suite struct States {
    /// Of a run and a bot, a card's own words can't come.
    private static let all: [(Stands, Row)] = [
        (.queued, ("queued", .goes, .muted)),
        (.working, ("working", .works, .good)),
        (.asksYou, ("needs you", .asks, .accent)),
        (.canGoOn, ("can go on", .asks, .accent)),
        (.waitsForClaude, ("waits for Claude", nil, .muted)),
        (.notStarting, ("Claude Code doesn't start", .failed, .bad)),
        (.failed, ("failed", .failed, .bad)),
        (.stopped, ("stopped", .stopped, .bad)),
        (.notStarted, ("not started", .stopped, .bad)),
        (.paused, ("paused", .stopped, .bad)),
        (.interrupted, ("interrupted", .stopped, .bad)),
    ]
    private static let cards: [(Stands, Row)] = [
        (.finished, ("finished", .asks, .accent)),
        (.comingIn, ("comes in", .goes, .good)),
        (.didntComeIn, ("didn't come in", .asks, .accent)),
        (.onNoBranch, ("can't start", .warns, .bad)),
    ]
    /// Those that another word of a card's row says.
    private static let unsaid: [Stands] = [.waitsForCards, .needsABot]

    private func bot(_ standing: Word<Stands>?) -> Standing? {
        BotInfo(
            id: "qa", name: "qa", description: "", face: Face(shape: 0, hue: 0), standing: standing
        ).state
    }

    private func run(_ standing: Word<Stands>) -> Standing? {
        RunSummary(
            number: 1, bot: "qa", channel: "#1", status: .known(.running), standing: standing,
            createdAtMs: 0, updatedAtMs: 0
        ).state
    }

    private func card(_ standing: Word<Stands>?, _ coming: Coming? = nil) -> Standing? {
        CardInfo(
            number: 1, column: .known(.ready), title: "x", priority: .known(.normal),
            updatedAtMs: 0, standing: standing, coming: coming
        ).state
    }

    @Test func everyStandingHasItsMarkAndWord() {
        #expect((Self.all + Self.cards).count + Self.unsaid.count == Stands.allCases.count)
        for (word, row) in Self.all {
            for standing in [bot(.known(word)), run(.known(word)), card(.known(word))] {
                #expect(matches(standing, row), "\(word)")
            }
        }
        for (word, row) in Self.cards { #expect(matches(card(.known(word)), row), "\(word)") }
        for word in Self.unsaid { #expect(card(.known(word)) == nil, "\(word)") }
        #expect(bot(nil) == nil && card(nil) == nil)
        for standing in [bot(.other("dreaming")), run(.other("dreaming")), card(.other("dreaming"))] {
            #expect(matches(standing, ("dreaming", nil, .muted)))
        }
    }

    /// The card is what's finished, and waits for your word.
    @Test func aRunThatEndedByItselfIsDone() {
        #expect(matches(run(.known(.finished)), ("done", .done, .muted)))
    }

    @Test func aCardSaysWhichComesInBeforeIt() {
        #expect(matches(card(.known(.comingIn), Coming(after: 81)), ("comes in after #81", .goes, .good)))
        #expect(card(.known(.comingIn), Coming())?.word == "comes in")
    }

    @Test func aRoutinesAndAFactorys() {
        #expect(matches(Standing.of(routine: .known(.on)), ("on", nil, .muted)))
        #expect(matches(Standing.of(routine: .known(.off)), ("off", nil, .muted)))
        let tripped = Standing.of(routine: .known(.tripped))
        #expect(matches(tripped, ("off after failing", .failed, .bad)))
        #expect(matches(Standing.of(routine: .other("resting")), ("resting", nil, .muted)))

        let factory = { (state: Word<FactoryState>, problem: String?) in
            Standing.of(
                factory: FactorySummary(id: "a", name: "a", state: state, problem: problem))
        }
        #expect(factory(.known(.ok), nil) == nil)
        let problem = "not loaded: forge.toml is missing"
        #expect(matches(factory(.known(.degraded), problem), (problem, .warns, .bad)))
        #expect(matches(factory(.other("asleep"), nil), ("asleep", nil, .muted)))
    }

    @Test func aWordFromElsewhereHidesNothing() {
        #expect(bot(.other("work\u{202E}ing\nnow"))?.word == "work⟨U+202E⟩ing␊now")
    }
}

/// 10:44 on Thursday 24 December 2026, as in the mockups.
let thursday = moment("2026-12-24T10:44:00Z")

func moment(_ iso: String) -> Moment {
    var calendar = Calendar(identifier: .gregorian)
    calendar.timeZone = .gmt
    return Moment(try! Date(iso, strategy: .iso8601), calendar: calendar)
}

@Test(arguments: [
    ("2026-12-24T09:05:59Z", "09:05"),
    ("2026-12-24T00:00:00Z", "00:00"),
    ("2026-12-23T23:59:59Z", "yesterday 23:59"),
    ("2026-12-22T11:05:00Z", "Tuesday 11:05"),
    ("2026-12-18T11:05:00Z", "Friday 11:05"),
    ("2026-12-17T11:05:00Z", "17 December"),
    ("2025-12-12T11:05:00Z", "12 December"),
    ("2026-12-25T02:00:00Z", "tomorrow 02:00"),
    ("2026-12-26T17:45:00Z", "Saturday 17:45"),
    ("2026-12-30T17:45:00Z", "Wednesday 17:45"),
    ("2026-12-31T09:00:00Z", "31 December 09:00"),
    ("2027-01-02T09:00:00Z", "2 January 09:00"),
])
func aTimeIsAsShortAsItStaysTrue(at: String, said: String) {
    #expect(thursday.when(moment(at).ms) == said)
}

@Test func aDayAloneIsItsDate() {
    let said = ["2026-12-18T11:00:00Z", "2026-12-02T16:00:00Z"].map { thursday.day(moment($0).ms) }
    #expect(said == ["18 December", "2 December"], "also in the week before")
}

@Test func aLengthIsInItsBiggestUnit() {
    let said = [-5, 40_000, 60_000, 150_000, 3_599_000, 3_600_000, 90_000_000].map(lasted)
    #expect(said == ["0 s", "40 s", "1 min", "2 min", "59 min", "1 h", "25 h"])
}

@Test func countsAreShortAndReadAloudWhole() {
    let short = [0, 96, 2_449, 31_900, 1_250_000, 3_000, 2_000_000, 3_400_000_000]
        .map(shortCount)
    #expect(short == ["0", "96", "2.4k", "31k", "1.2M", "3k", "2M", "3.4B"])
    #expect([96, 412_300, 1_250_000].map(countAloud) == ["96", "412 thousand", "1.2 million"])
}

@Test func howManyWaitElsewhereIsSaidByNumber() {
    #expect(waitForYou(1) == "1 waits for you")
    #expect(waitForYou(4) == "4 wait for you")
}
