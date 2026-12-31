import Testing

@testable import ForgeText
@testable import ForgeWire

private func run(_ number: Int, _ standing: Stands, at: Int, card: Int? = nil) -> RunSummary {
    RunSummary(
        number: number, bot: "qa", channel: "all", status: .known(.running), standing: .known(standing),
        createdAtMs: 0, updatedAtMs: at, card: card, cardTitle: card.map { _ in "Export as CSV" })
}

@Test func onlyRunsThatWaitWithoutAnAskAreLeft() {
    let waits: Set<Stands> = [.interrupted, .canGoOn, .notStarting]
    for standing in Stands.allCases {
        #expect((LeftRun(run(1, standing, at: 0), .nobody) != nil) == waits.contains(standing), "\(standing)")
    }
}

@Test func theRunThatWaitedLongestIsFirst() {
    let left = LeftRun.all(
        in: [run(9, .interrupted, at: 30, card: 4), run(8, .working, at: 1), run(7, .canGoOn, at: 20)], .nobody)
    #expect(left.map(\.run.number) == [7, 9])
    #expect(left.map(\.head) == ["qa can go on", "qa was interrupted"])
    #expect(left.last?.title == "Export as CSV")
}
