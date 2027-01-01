import Foundation
import Testing

@testable import ForgeText

struct PauseTimeTests {
    @Test func todayUsesOnlyThe24HourClockAndOtherDaysKeepTheDate() throws {
        let format = ISO8601DateFormatter()
        let now = try #require(format.date(from: "2027-01-01T14:30:00Z"))
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = try #require(TimeZone(secondsFromGMT: 0))
        let moment = Moment(now, calendar: calendar)
        func ms(_ text: String) throws -> Int {
            Int(try #require(format.date(from: text)).timeIntervalSince1970 * 1_000)
        }
        #expect(moment.pauseTime(try ms("2027-01-01T14:05:00Z")) == "14:05")
        #expect(moment.pauseTime(try ms("2026-12-31T14:05:00Z")) == "31 December, 14:05")
        #expect(moment.pauseTime(try ms("2027-01-01T00:05:00Z")) == "00:05")
        calendar.timeZone = try #require(TimeZone(secondsFromGMT: -8 * 3_600))
        let local = Moment(now, calendar: calendar)
        #expect(local.pauseTime(try ms("2027-01-01T07:05:00Z")) == "31 December, 23:05")
    }
}
