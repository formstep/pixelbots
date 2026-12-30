import Testing

@testable import ForgeText
@testable import ForgeWire

// The Mac's own cases (crates/forge/src/tui/factory/overview/tests.rs).

private let hour = 3_600_000

private func run(
    _ number: Int, _ status: RunStatus, ago: Int = hour, bot: String = "developer",
    channel: String = "all", card: Int? = nil, title: String? = nil, routine: String? = nil,
    asked: String? = nil, error: String? = nil, said: String? = nil
) -> RunSummary {
    let at = thursday.ms - ago
    // Where a run is listed goes by its status, not by its standing.
    return RunSummary(
        number: number, bot: bot, channel: channel, status: .known(status),
        standing: .other("x"), createdAtMs: at, updatedAtMs: at, error: error, card: card,
        cardTitle: title, routine: routine, asked: asked, said: said)
}

private func routine(_ name: String, _ on: RoutineSwitch, due: Int? = nil) -> RoutineInfo {
    RoutineInfo(
        name: name, action: .bot("qa"), switch: .known(on), nextMs: due.map { thursday.ms + $0 })
}

private func list(_ routines: [RoutineInfo], here: Bool = true, paused: Int? = nil) -> RoutineList {
    RoutineList(here: here, pausedAtMs: paused, routines: routines)
}

private func usage(_ tokens: Int, of daily: Int, day: Int = 0) -> UsageSummary {
    UsageSummary(
        dailyTokens: daily, today: .init(tokens: tokens),
        week: [.init(fromMs: thursday.ms + day * 24 * hour, tokens: tokens)], failed: 0, asks: 0)
}

private func overview(
    _ runs: [RunSummary] = [], _ routines: RoutineList? = nil, _ usage: UsageSummary? = nil
) -> Overview {
    Overview(runs: runs, routines: routines, usage: usage, at: thursday)
}

extension Overview {
    fileprivate func group(_ kind: Kind) -> Group? {
        groups.first { $0.kind == kind }
    }

    /// The runs' numbers and the routines' names in a group.
    fileprivate func names(_ kind: Kind) -> [String] {
        (group(kind)?.lines ?? []).map { line in
            switch line {
            case .spent: "spent"
            case .failed(let run), .going(let run), .ended(let run): "\(run.number)"
            case .tripped(let routine), .due(let routine, _): routine.name
            }
        }
    }
}

@Test(arguments: [
    (RunStatus.proposed, Overview.Kind.now), (.queued, .now), (.running, .now), (.waiting, .now),
    (.suspended, .now), (.interrupted, .now), (.failed, .look), (.completed, .lately),
    (.cancelled, .lately), (.rejected, .lately),
])
func aRunIsListedOnceByHowItStands(status: RunStatus, kind: Overview.Kind) {
    #expect(overview([run(1, status)]).groups.map(\.kind) == [kind])
}

@Test func aRunInAStateTheAppDoesntKnowIsListed() {
    var unknown = run(1, .running)
    unknown.status = .other("dreaming")
    #expect(overview([unknown]).names(.now) == ["1"])
}

@Test func aFailedRunIsLookedAtUntilTheSameWorkIsTriedAgain() {
    let failed = run(1, .failed)
    let cases: [(newer: RunSummary, older: RunSummary, lookedAt: Bool)] = [
        (run(2, .running), failed, false),
        (run(2, .completed, bot: "qa"), failed, true),
        (run(2, .completed, channel: "@developer"), failed, true),
        (run(2, .completed, card: 61), failed, true),
        (run(2, .completed, card: 61), run(1, .failed, card: 61), false),
        (run(2, .completed, card: 62), run(1, .failed, card: 61), true),
        (run(2, .completed, routine: "scan"), run(1, .failed, routine: "scan"), false),
        (run(2, .completed, routine: "draft"), run(1, .failed, routine: "scan"), true),
        (run(2, .completed, card: 61, routine: "scan"), run(1, .failed, routine: "scan"), true),
    ]
    for (at, given) in cases.enumerated() {
        let shown = overview([given.newer, given.older])
        #expect(shown.names(.look) == (given.lookedAt ? ["1"] : []), "case \(at)")
        #expect(shown.names(.lately).contains("1") == !given.lookedAt, "it's not lost: \(at)")
    }
}

@Test func whatEndedGoesAfterAWhile() {
    let ended = overview([
        run(9, .completed, ago: 2 * hour), run(8, .completed, ago: hour),
        run(7, .completed, ago: 24 * hour),
    ])
    #expect(ended.names(.lately) == ["8", "9"], "the newest end first")
    #expect(overview([run(1, .failed, ago: 71 * hour)]).names(.look) == ["1"])
    #expect(overview([run(1, .failed, ago: 72 * hour)]).groups == [])
}

@Test func whatsAtWorkComesFirstInTheOrderItWasMade() {
    let left = (3...40).reversed().map { run($0, .interrupted, ago: 900 * hour) }
    let going = overview(left + [run(2, .waiting), run(1, .running)])
    #expect(going.names(.now).prefix(4) == ["1", "2", "40", "39"])
    #expect(going.group(.now)?.lines.count == 12)
    #expect(going.group(.now)?.more == 28)
}

@Test func nextAreTheRoutinesThatWillStart() {
    let all = [
        routine("tomorrow", .on, due: 20 * hour), routine("soon", .on, due: hour),
        routine("off", .off, due: hour), routine("on-a-commit", .on),
    ]
    #expect(overview([], list(all)).names(.next) == ["soon", "tomorrow"])
    #expect(overview([], list(all, paused: 1)).names(.next) == [])
    #expect(overview([], list(all, here: false)).names(.next) == [])
    let spent = overview([], list(all), usage(5, of: 5))
    #expect(spent.names(.next) == ["tomorrow"], "not today any more")
    let many = (1...9).map { routine("r\($0)", .on, due: $0 * 1_000) }
    #expect(overview([], list(many)).group(.next)?.lines.count == 5)
    #expect(overview([], list(many)).group(.next)?.more == 4)
}

@Test func aRoutineThatWentOffStandsForItsFailedRuns() {
    let runs = [
        run(3, .failed, routine: "heal"), run(2, .failed, routine: "heal"),
        run(1, .failed, routine: "scan"),
    ]
    let shown = overview(runs, list([routine("heal", .tripped), routine("scan", .on)]))
    #expect(shown.names(.look) == ["1", "heal"])
}

@Test func aBadDayLeavesRoomForWhatElseNeedsALook() {
    let failed = (1...30).reversed().map { run($0, .failed, card: $0) }
    let shown = overview(failed, list([routine("heal", .tripped)]), usage(9, of: 5))
    #expect(shown.names(.look).first == "spent")
    #expect(shown.names(.look).last == "heal")
    #expect(shown.group(.look)?.lines.count == 10)
    #expect(shown.group(.look)?.more == 22)
}

@Test func tokensAreUsedOnlyOnTheirDay() {
    #expect(overview([], nil, usage(4, of: 5)).groups == [])
    #expect(overview([], nil, usage(5, of: 5)).names(.look) == ["spent"])
    #expect(overview([], nil, usage(5, of: 5, day: -1)).groups == [])
    #expect(overview([], nil, usage(0, of: 0)).names(.look) == ["spent"])
}

@Test func theMenuCountsWhatNeedsALook() {
    let failed = (1...30).reversed().map { run($0, .failed, card: $0) }
    #expect(overview(failed, list([routine("heal", .tripped)])).lookingFor == 31)
    #expect(overview([run(1, .running)]).lookingFor == 0)
}

@Test func whatARunIsFor() {
    let work = { (run: RunSummary) in Work(run, .nobody) }
    let titled = run(1, .running, card: 62, title: "Export\u{202E} button")
    #expect(work(titled) == .card(62, title: "Export⟨U+202E⟩ button"))
    #expect(work(run(1, .running, card: 9)) == .card(9, title: nil))
    #expect(work(run(1, .running, routine: "scan", asked: "x")) == .words("scan"))
    let asked = run(1, .running, asked: " @developer  fix\tit\nand more")
    #expect(work(asked) == .words("fix it"))
    #expect(work(run(1, .running, asked: "@developers fix it")) == .words("@developers fix it"))
    #expect(work(run(1, .running, asked: "@developer")) == .words("@developer"))
    #expect(work(run(1, .running)) == .words("from the factory's chat"))
    #expect(work(run(1, .running, channel: "@qa")) == .words("from @qa"))
    #expect(work(run(1, .running, channel: "csv-export")) == .words("from csv-export"))
}

@Test func whatCameOfARun() {
    #expect(run(1, .failed, error: "exited\n 1").failure == "developer failed: exited 1")
    #expect(run(1, .failed).failure == "developer failed")
    #expect(run(1, .failed, bot: "lead").failure == "lead failed")
    #expect(run(1, .completed, said: "\n \nDone  it.\nMore").outcome == "Done it.")
    #expect(run(1, .completed, said: " \n").outcome == nil)
    // As on the Mac, its line then says what it was for.
    #expect(run(1, .completed, said: "```sh\ncargo test\n```").outcome == nil)
    #expect(run(1, .completed, said: "| a |\n|---|\n| 1 |").outcome == nil)
    #expect(run(1, .cancelled, said: "I'm on it").outcome == nil, "it isn't what came of it")
    #expect(routine("a", .on).starts == "qa")
}
