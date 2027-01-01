import Testing

@testable import ForgeText
@testable import ForgeWire

// What Used says, by the Mac's rules and what was agreed for the phone
// (apps/ios/DESIGN.md, Used).

private let minute = 60_000
private let hour = 60 * minute
/// Midnight before `thursday`.
private let midnight = thursday.ms - thursday.ms % (24 * hour)

private func limit(_ percent: Int, _ name: String = "session", resets: Int? = 3 * hour) -> UsageLimit {
    UsageLimit(name: name, percent: percent, resetsAtMs: resets.map { thursday.ms + $0 })
}

private func parts(
    _ limits: [UsageLimit]?, unread: String? = nil, ago: Int = 0, problem: String? = nil,
    says: Bool = false, goesOn: Bool? = true, waiting: [Int] = [], isAway: Bool = false
) -> [LimitsPart] {
    let read = limits.map { LimitsRead(atMs: thursday.ms - ago, limits: $0) }
    let runs = waiting.map { number in
        RunSummary(
            number: number, bot: "mobile", channel: "#86", status: .known(.waiting),
            standing: .known(.waitsForClaude), createdAtMs: 0, updatedAtMs: 0)
    }
    return LimitsPart.all(
        KnownLimits(
            UsageLimits(providers: [ProviderLimits(name: "Claude", read: read, unread: unread)]),
            goesOn: goesOn),
        problem: problem, says: says, runs: runs, isAway: isAway, at: thursday)
}

@Test func aLimitSaysHowMuchAndWhenItResets() throws {
    let part = try #require(parts([limit(47), limit(3, "week, Fable", resets: nil)]).first)
    #expect(part.label == "Your Claude limits")
    #expect(part.about == "All your use of Claude counts, also outside Pixelbots.")
    #expect(part.failure == nil && part.instead == nil && part.note == nil)
    #expect(part.lines.map(\.percent) == [47, 3])
    let at = thursday.clock(thursday.ms + 3 * hour)
    #expect(part.lines.map(\.spoken) == ["session, 47 percent, resets \(at)", "week, Fable, 3 percent"])
}

@Test func aLimitNearlyUsedOrReachedSaysSoInWords() {
    let said = [89, 90, 99, 100, 130].map { parts([limit($0)])[0].lines[0].standing?.word }
    #expect(said == [nil, "nearly used", "nearly used", "reached", "reached"])
}

/// Nobody knows how much of it is used then, so it warns of nothing.
@Test func aLimitWhoseResetHasPassedHasNoPercent() throws {
    for resets in [0, -hour] {
        let part = parts([limit(100, resets: resets)], waiting: [152])[0]
        #expect(part.lines[0].percent == nil && part.lines[0].standing == nil)
        #expect(part.lines[0].spoken == "session, its reset has passed")
        #expect(part.note == nil)
    }
}

@Test func aReachedLimitSaysWhatBecomesOfTheRunsThatWaitForIt() {
    let note = { (goesOn: Bool?, waiting: [Int]) in
        parts([limit(100)], goesOn: goesOn, waiting: waiting)[0].note
    }
    #expect(note(true, [152]) == "Run #152 goes on by itself once the limit resets.")
    #expect(note(true, [152, 150]) == "2 runs go on by themselves once the limit resets.")
    #expect(note(false, [152]) == "Pixelbots asks you about run #152 once the limit resets.")
    #expect(note(false, [152, 150]) == "Pixelbots asks you about 2 runs once the limit resets.")
    #expect(note(nil, [152]) == nil, "the setting isn't known, and nothing is guessed")
    #expect(note(true, []) == nil)
    #expect(parts([limit(99)], waiting: [152])[0].note == nil)
}

@Test func olderNumbersSayOfWhenTheyAre() {
    let at = { (ago: Int) in "Your Claude limits · as of \(thursday.when(thursday.ms - ago))" }
    #expect(parts([limit(1)], ago: 10 * minute)[0].label == "Your Claude limits")
    #expect(parts([limit(1)], ago: 11 * minute)[0].label == at(11 * minute))
    #expect(parts([limit(1)], ago: 3 * minute, isAway: true)[0].label == at(3 * minute))
    #expect(parts([limit(1)], unread: "x", ago: 3 * minute)[0].label == at(3 * minute))
    #expect(at(20 * hour).contains("as of yesterday "))
}

@Test func limitsThatCantBeReadSayWhy() {
    let first = parts(nil, unread: "Claude Code didn't answer in time")
    #expect(first[0].failure == "can't be read: Claude Code didn't answer in time")
    #expect(first[0].about != nil)
    let since = parts([limit(1)], unread: "Claude Code didn't answer in time")[0]
    #expect(since.failure == "can't be read now: Claude Code didn't answer in time")
    #expect(since.lines.count == 1, "what was read stays")
    #expect(parts([limit(1)], problem: "Your Mac didn't answer.")[0].failure == "can't be read now: Your Mac didn't answer.")
    // The page has said it: the numbers stay, and a part without any goes.
    let said = parts([limit(1)], problem: "no", says: true)
    #expect(said[0].failure == nil && said[0].label.contains("as of"))
    #expect(parts(nil, problem: "no", says: true) == [])
}

@Test func beforeAnythingIsReadItsOnItsWay() {
    #expect(parts(nil)[0].instead == .loading)
    #expect(parts(nil)[0].about == nil)
    let all = { LimitsPart.all(nil, problem: nil, runs: [], isAway: $0, at: thursday) }
    #expect(all(false).map(\.instead) == [.loading])
    #expect(all(true) == [], "nothing is, without the Mac")
    let none = parts([])[0]
    #expect(none.instead == .noLimits("Claude gives no limits now."))
    #expect(none.about == nil)
}

// MARK: The factory's days

private func usage(
    _ tokens: [Int], daily: Int = 2_000_000, lastFrom: Int = midnight, asks: Int = 0, answered: Int? = nil, failed: Int = 0
) -> UsageSummary {
    let count = tokens.count
    return UsageSummary(
        dailyTokens: daily, today: .init(tokens: tokens.last ?? 0),
        week: tokens.enumerated().map { index, used in
            .init(fromMs: lastFrom - (count - 1 - index) * 24 * hour, tokens: used)
        },
        failed: failed, asks: asks, answeredInMs: answered)
}

@Test func theDaysGoFromTodayBack() {
    let used = UsedDays(usage([890_000, 1_300_000, 1_200_000, 412_000]), at: thursday)
    #expect(used.days.map(\.name) == ["Today", "Wednesday", "Tuesday", "Monday"])
    #expect(used.days.map(\.words) == ["412k of 2M tokens", "1.2M", "1.3M", "890k"])
    #expect(used.days[0].spoken == "Today, 412 thousand of 2 million tokens")
    #expect(used.days[1].spoken == "Wednesday, 1.2 million tokens")
}

/// With a limit that's never to be reached every bar would be empty.
@Test func aDayIsComparedWithItsLimitOrTheBusiestDay() {
    #expect(UsedDays(usage([890_000, 412_000]), at: thursday).longest == 2_000_000)
    #expect(UsedDays(usage([2_500_000, 412_000]), at: thursday).longest == 2_500_000)
    let free = UsedDays(usage([890_000, 412_000], daily: 1_000_000_000_000), at: thursday)
    #expect((free.longest, free.days[0].words) == (890_000, "412k tokens"))
    #expect(free.days[0].spoken == "Today, 412 thousand tokens")
}

/// The Mac away since before midnight, or a page left open past it.
@Test func whatWasReadOfYesterdayIsNotTodays() {
    let used = UsedDays(
        usage([1, 890_000, 1_300_000, 412_000], lastFrom: midnight - 24 * hour, asks: 3),
        at: thursday)
    #expect(used.days.map(\.name) == ["Wednesday", "Tuesday", "Monday", "Sunday"])
    #expect(used.days[0].words == "412k", "without the limit, as other days")
    #expect(used.facts == [])
}

/// The phone may be elsewhere than the Mac: its Thursday is a Thursday.
@Test func aDayIsTheMacsInAnotherTimeZone() {
    for hours in [-6, 6] {
        let used = UsedDays(usage([1, 2, 3, 4], lastFrom: midnight + hours * hour), at: thursday)
        #expect(used.days.map(\.name) == ["Today", "Wednesday", "Tuesday", "Monday"], "\(hours)")
    }
}

@Test func howOftenItNeededYouIsSaidInWords() {
    let needed = { (asks: Int, answered: Int?) in
        UsedDays(usage([1], asks: asks, answered: answered), at: thursday).facts[0]
    }
    #expect(needed(0, nil) == Fact("needed you", "not today"))
    #expect(needed(1, nil).value == "once today")
    #expect(needed(1, 240_000).value == "once today, answered in 4 min")
    #expect(needed(3, nil).value == "3 times today")
    #expect(needed(3, 240_000).value == "3 times today, answered in 4 min on average")
    let wrong = [0, 1, 2].map { UsedDays(usage([1], failed: $0), at: thursday).facts[1] }
    #expect(wrong[0] == Fact("went wrong", "no run failed today"))
    #expect(wrong.map(\.value) == ["no run failed today", "1 run failed today", "2 runs failed today"])
}
