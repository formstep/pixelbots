import Testing

@testable import ForgeText
@testable import ForgeWire

private let leader = Leader.bot(lead)

private func run(
    _ status: RunStatus = .completed, _ standing: Stands = .finished, card: Int? = nil,
    routine: String? = nil, asked: String? = nil, error: String? = nil, outside: [String] = []
) -> RunSummary {
    RunSummary(
        number: 152, bot: "qa", channel: card.map { "#\($0)" } ?? "all", status: .known(status),
        standing: .known(standing), createdAtMs: 0, updatedAtMs: 0, error: error, card: card,
        routine: routine, asked: asked, tokensIn: 18_000, tokensOut: 2_000, taintSources: outside)
}

private func step(_ kind: StepKind, _ tool: String?, _ summary: String?, _ status: StepStatus = .finished)
    -> StepInfo
{
    StepInfo(kind: .known(kind), tool: tool, status: .known(status), summary: summary)
}

@Test func aRunsPageSaysWhatItWasForAndWhatItDid() {
    let steps = [
        step(.modelCall, nil, nil), step(.toolCall, "read_file", "read_file src/pay.rs"),
        step(.toolCall, "run_command", "run_command cargo test", .failed),
    ]
    let its = run(.failed, .failed, card: 84, error: "exit 101")
    var listed = its
    listed.cardTitle = "Retry a payment"
    let page = RunPage(RunDetail(run: its, steps: steps), listed: listed, leader)
    #expect(page.title == "Retry a payment")
    #expect(page.failure == "exit 101" && page.warning == nil)
    #expect(page.facts == [Fact("used", "18k tokens in, 2k out")])
    // The newest first, and nothing of the model's own calls.
    #expect(page.steps.map(\.verb) == ["run", "read"])
    #expect(page.steps.map(\.isFailed) == [true, false])
}

@Test func whatARunReadFromOutsideIsSaid() {
    let its = run(asked: "Look at the shop", outside: ["the page example.com", "an email"])
    let page = RunPage(RunDetail(run: its, steps: []), listed: nil, leader)
    #expect(page.title == "Look at the shop")
    #expect(page.facts.first == Fact("in", "the factory's chat"))
    #expect(page.failure == nil)
    #expect(page.warning == "It has read content from outside: the page example.com, an email.")
}

@Test func onlyARunThatStoppedOnItsWayCanGoOn() {
    for (status, standing) in [
        (RunStatus.interrupted, Stands.interrupted), (.suspended, .paused), (.waiting, .canGoOn),
        (.waiting, .waitsForClaude),
    ] {
        #expect(run(status, standing).canGoOn)
    }
    for (status, standing) in [
        (RunStatus.running, Stands.working), (.waiting, .asksYou), (.completed, .finished),
        (.failed, .failed), (.cancelled, .stopped),
    ] {
        #expect(!run(status, standing).canGoOn)
    }
}

@Test func aRoutineSaysWhatItStartsAndWhatCameOfIt() {
    let its = RoutineInfo(
        name: "nightly-e2e", action: .bot("qa"), switch: .known(.on), when: "every day at 02:00",
        project: "shop", guards: ["1 run a day"])
    #expect(readable(its.name) == "Nightly e2e")
    #expect(
        its.facts == [
            Fact("when", "every day at 02:00"), Fact("starts", "qa, in shop"),
            Fact("at most", "1 run a day"),
        ])
    let fire = { (outcome: RoutineFire.Outcome, status: RunStatus?) in
        RoutineFire(
            event: "02:00", outcome: .known(outcome), firedAtMs: 0,
            run: status.map { .init(number: 7, status: .known($0)) })
    }
    #expect(fire(.started, .failed).standing?.word == "failed")
    #expect(fire(.started, .failed).refusal == nil)
    #expect(fire(.factoryOverBudget, nil).refusal == "the factory's budget is used")
    #expect(fire(.factoryOverBudget, nil).standing == nil)
}
