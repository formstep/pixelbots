import Foundation
import Testing

@testable import ForgeText
@testable import ForgeWire

struct HappeningsTests {
    private static let now = 1_798_109_040_000
    private static let hour = 3_600_000

    private static var moment: Moment {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "UTC") ?? .gmt
        return Moment(Date(timeIntervalSince1970: Double(now) / 1_000), calendar: calendar)
    }

    private static func run(
        _ number: Int, _ status: RunStatus, _ standing: Stands, card: Int? = nil, ago hours: Int = 0,
        error: String? = nil, said: String? = nil
    ) -> RunSummary {
        RunSummary(
            number: number, bot: "qa", channel: card.map { "#\($0)" } ?? "all",
            status: .known(status), standing: .known(standing),
            createdAtMs: now - hours * hour, updatedAtMs: now - hours * hour - number, error: error,
            card: card, cardTitle: card.map { "Card \($0)" }, said: said)
    }

    private static func events(_ runs: [RunSummary]) -> [Happenings.Event] {
        Happenings(runs: runs, Leader(projects: nil, bots: nil), at: moment).days.flatMap(\.events)
    }

    @Test func onlyWhatMattersIsTold() {
        let told = Self.events([
            Self.run(1, .completed, .finished, card: 1, said: "It works.\n\nMore."),
            Self.run(2, .waiting, .asksYou, card: 2),
            Self.run(3, .failed, .failed, card: 3, error: "exit 1"),
            // It goes on, you stopped it, and an answer in a chat.
            Self.run(4, .running, .working, card: 4),
            Self.run(5, .cancelled, .stopped, card: 5),
            Self.run(6, .completed, .finished),
        ])
        #expect(told.map(\.does) == ["finished", "needs your answer", "got stuck"])
        #expect(told.map(\.about) == ["Card 1", "Card 2", "Card 3"])
        #expect(told[0].outcome == "It works.")
        #expect(!told[2].spoken.contains("exit 1"), "why is on its run")
    }

    @Test func aCardIsToldOfOnceByTheLastThatHappened() {
        let told = Self.events([
            Self.run(1, .failed, .failed, card: 7, ago: 2),
            Self.run(2, .completed, .finished, card: 7, ago: 1),
        ])
        #expect(told.map(\.does) == ["finished"])
        // One that's tried again now isn't stuck.
        #expect(
            Self.events([
                Self.run(1, .failed, .failed, card: 7, ago: 2),
                Self.run(2, .running, .working, card: 7),
            ]).isEmpty)
    }

    @Test func theDaysHaveNamesAndEndAfterTwoWeeks() {
        let days = Happenings(
            runs: [0, 24, 48, 240, 400].enumerated().map {
                Self.run($0.offset + 1, .completed, .finished, card: $0.offset + 1, ago: $0.element)
            }, Leader(projects: nil, bots: nil), at: Self.moment
        ).days
        #expect(days.count == 4)
        #expect(days.prefix(2).map(\.name) == ["Today", "Yesterday"])
        #expect(days[2].name.hasSuffix("day") && days[3].name.hasSuffix("December"))
    }
}
