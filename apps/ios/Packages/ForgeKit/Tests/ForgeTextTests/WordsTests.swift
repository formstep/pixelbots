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
    @Test func aBots() {
        #expect(Standing.of(bot: .known(.idle)) == nil)
        let rows: [(BotStatus, Row)] = [
            (.queued, ("queued", .goes, .muted)),
            (.running, ("working", .goes, .good)),
            (.waiting, ("asks you", .asks, .accent)),
            (.interrupted, ("interrupted", .stopped, .bad)),
        ]
        #expect(rows.count == BotStatus.allCases.count - 1)
        for (status, row) in rows {
            #expect(matches(Standing.of(bot: .known(status)), row), "\(status)")
        }
        #expect(matches(Standing.of(bot: .other("dreaming")), ("dreaming", nil, .muted)))
    }

    @Test func aRuns() {
        let rows: [(RunStatus, Row)] = [
            (.queued, ("queued", .goes, .muted)),
            (.running, ("working", .goes, .good)),
            (.waiting, ("asks you", .asks, .accent)),
            (.proposed, ("asks you", .asks, .accent)),
            (.completed, ("done", .done, .muted)),
            (.failed, ("failed", .failed, .bad)),
            (.cancelled, ("stopped", .stopped, .bad)),
            (.rejected, ("not started", .stopped, .bad)),
            (.suspended, ("paused", .stopped, .bad)),
            (.interrupted, ("interrupted", .stopped, .bad)),
        ]
        #expect(rows.count == RunStatus.allCases.count)
        for (status, row) in rows {
            #expect(matches(Standing.of(run: .known(status), waits: nil), row), "\(status)")
        }
        let unknown = Standing.of(run: .other("dreaming"), waits: nil)
        #expect(matches(unknown, ("dreaming", nil, .muted)))
    }

    @Test func aRunsThatWaits() {
        let asks: Row = ("asks you", .asks, .accent)
        let rows: [(WaitReason, Row)] = [
            (.permission, asks), (.gate, asks), (.budget, asks), (.you, asks),
            // Another bot's answer: it's at work, as everywhere on the Mac.
            (.question, ("working", .goes, .good)),
            (.provider, ("waits for Claude", .asks, .accent)),
            (.start, ("Claude Code doesn't start", .failed, .bad)),
        ]
        #expect(rows.count == WaitReason.allCases.count)
        for (reason, row) in rows {
            let standing = Standing.of(run: .known(.waiting), waits: .known(reason))
            #expect(matches(standing, row), "\(reason)")
        }
        let unknown = Standing.of(run: .known(.waiting), waits: .other("coffee"))
        #expect(matches(unknown, ("coffee", nil, .muted)))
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
        let standing = Standing.of(bot: .other("work\u{202E}ing\nnow"))
        #expect(standing?.word == "work⟨U+202E⟩ing␊now")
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
    let short = [0, 96, 2_449, 31_900, 1_250_000, 3_000, 2_000_000].map(shortCount)
    #expect(short == ["0", "96", "2.4k", "31k", "1.2M", "3k", "2M"])
    let used = { (tokens: Int, daily: Int) in
        TokensToday(
            UsageSummary(dailyTokens: daily, today: .init(tokens: tokens), week: []))
    }
    let day = used(412_300, 2_000_000)
    #expect(day.words == "412k of 2M")
    #expect(day.aloud == "412 thousand of 2 million")
    #expect(abs(day.share - 0.206) < 0.001)
    #expect(used(0, 2_000_000).aloud == "None of 2 million")
    #expect(used(9, 3).share == 1)
    #expect(used(0, 0).share == 1)
}

@Test(
    arguments: [
        (Ask.permission(.command), "to run a command"),
        (.permission(.file(.known(.read))), "to read a file"),
        (.permission(.file(.known(.write))), "to write a file"),
        (.permission(.file(.known(.delete))), "to delete a file"),
        (.permission(.card), "to change a card"),
        (.permission(.tool), "to call a tool"),
        (.budget, "to go on"),
        (.runStart(bot: "reviewer"), "to start reviewer"),
        (.runStart(bot: "q\u{202E}a"), "to start q⟨U+202E⟩a"),
        (.gate, "at a gate"),
        (.question(about: "which\u{200B} mock"), "which⟨U+200B⟩ mock"),
        (.permission(.file(.other("rename"))), nil),
        (.permission(.other("robot")), nil),
        (.other("oracle"), nil),
    ] as [(Ask, String?)])
func whatABotAsksIsSaidInAFewWords(ask: Ask, said: String?) {
    #expect(ask.inAFewWords(card: nil, .unknown) == said)
}

@Test func aNoticeSaysWhoAsks() {
    let notice = { (by: String, ask: Ask) in
        ApprovalInfo(id: 1, requestedBy: by, ask: ask, createdAtMs: 0).notice(.bot(travis))
    }
    #expect(notice("developer", .permission(.command)) == "developer asks to run a command")
    #expect(notice("lead", .budget) == "Travis asks to go on")
    #expect(notice("forge", .other("oracle")) == "Forge asks you something")
}

/// Letter for letter as crates/forge/src/asks/done.rs.
@Test func whetherACardIsDoneIsAskedAsOnTheMac() {
    let asked = { (done: Ask.Done) in
        ApprovalInfo(id: 1, requestedBy: "developer", ask: .done(done), createdAtMs: 0)
            .notice(.bot(travis))
    }
    #expect(asked(.init(card: 80)) == "#80 is finished: done?")
    #expect(asked(.init(card: 80, workflow: "feature")) == "#80 has gone through feature: done?")
    #expect(asked(.init(card: 80, workflow: "a\u{202E}b")) == "#80 has gone through a⟨U+202E⟩b: done?")
    #expect(asked(.init(card: 80, missed: .init(again: false))) == "#80 is finished: done?")
    #expect(
        asked(.init(card: 80, workflow: "feature", missed: .init(again: true)))
            == "#80 didn't come in, twice in a row: try again?")
}

@Test func whatABotUsedIsSaidShort() {
    let used = { UsageSummary.BotUse(name: "qa", tokens: $0, runs: $1).words }
    #expect(used(164_200, 3) == "164k tokens in 3 runs")
    #expect(used(96, 1) == "96 tokens in 1 run")
}

@Test func aQuestionNamesItsCard() {
    let ask = Ask.question(about: "which mock to build")
    #expect(ask.inAFewWords(card: 62, .unknown) == "which mock to build for #62")
    #expect(Ask.runStart(bot: "lead").inAFewWords(card: nil, .bot(travis)) == "to start Travis")
    #expect(waitForYou(1) == "1 waits for you")
    #expect(waitForYou(4) == "4 wait for you")
}
