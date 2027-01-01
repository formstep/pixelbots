import Foundation

/// A length of time in its biggest unit, as the terminal says it: `40 s`,
/// `4 min`, `3 h`.
public func lasted(ms: Int) -> String {
    switch ms / 1_000 {
    case ..<60: "\(max(0, ms / 1_000)) s"
    case let seconds where seconds < 3_600: "\(seconds / 60) min"
    case let seconds: "\(seconds / 3_600) h"
    }
}

/// The same to be read aloud: `40 seconds`.
public func aloud(lasted: String) -> String {
    let parts = lasted.split(separator: " ")
    guard parts.count == 2, let unit = ["s": "second", "min": "minute", "h": "hour"][parts[1]]
    else { return lasted }
    return "\(parts[0]) \(unit)\(parts[0] == "1" ? "" : "s")"
}

/// Times in words as seen from one moment (docs/spec-ios.md §4.9).
public struct Moment: Sendable {
    public var ms: Int
    var calendar: Calendar

    public init(_ now: Date, calendar: Calendar) {
        ms = Int((now.timeIntervalSince1970 * 1_000).rounded())
        self.calendar = calendar
    }

    /// `10:46`, `yesterday 15:20`, `Tuesday 11:05`, `12 December`; and of
    /// what's to come `tomorrow 02:00`, `Friday 17:45`, `2 January 09:00`.
    public func when(_ atMs: Int) -> String {
        let time = clock(atMs)
        let at = date(atMs)
        let away = days(to: at)
        return switch away {
        case 0: time
        case -1: "yesterday \(time)"
        case 1: "tomorrow \(time)"
        case -6...6: "\(weekday(atMs)) \(time)"
        case ..<0: day(at)
        default: "\(day(at)) \(time)"
        }
    }

    /// `at 10:46`, `yesterday 15:20`, `on Tuesday 11:05`: in a sentence.
    func said(_ atMs: Int) -> String {
        let when = when(atMs)
        return isSameDay(atMs, ms) ? "at \(when)" : isYesterday(atMs) ? when : "on \(when)"
    }

    /// `Tuesday`
    func weekday(_ atMs: Int) -> String {
        Self.weekdays[calendar.component(.weekday, from: date(atMs)) - 1]
    }

    /// `12 December`
    public func day(_ atMs: Int) -> String {
        day(date(atMs))
    }

    /// A quiet day label for results, without a time.
    public func relativeDay(_ atMs: Int) -> String {
        if isSameDay(atMs, ms) { return "today" }
        if isYesterday(atMs) { return "yesterday" }
        return day(atMs)
    }

    /// A pause keeps its clock time, with the date once it isn't today.
    public func pauseTime(_ atMs: Int) -> String {
        let time = clock(atMs)
        return isSameDay(atMs, ms) ? time : "\(day(atMs)), \(time)"
    }

    /// `10:46`
    public func clock(_ atMs: Int) -> String {
        let parts = calendar.dateComponents([.hour, .minute], from: date(atMs))
        let two = { (part: Int?) in (part ?? 0) < 10 ? "0\(part ?? 0)" : "\(part ?? 0)" }
        return "\(two(parts.hour)):\(two(parts.minute))"
    }

    func isSameDay(_ aMs: Int, _ bMs: Int) -> Bool {
        calendar.isDate(date(aMs), inSameDayAs: date(bMs))
    }

    func isYesterday(_ atMs: Int) -> Bool {
        days(to: date(atMs)) == -1
    }

    /// Calendar days may be shorter or longer than 24 hours.
    func nextDay(after ms: Int) -> Int {
        guard let day = calendar.dateInterval(of: .day, for: date(ms)),
              let end = Int(exactly: (day.end.timeIntervalSince1970 * 1_000).rounded()) else { return ms }
        return end
    }

    private func date(_ ms: Int) -> Date {
        Date(timeIntervalSince1970: Double(ms) / 1_000)
    }

    private func days(to at: Date) -> Int {
        let days = calendar.dateComponents(
            [.day], from: calendar.startOfDay(for: date(ms)), to: calendar.startOfDay(for: at))
        return days.day ?? 0
    }

    private func day(_ at: Date) -> String {
        let month = Self.months[calendar.component(.month, from: at) - 1]
        return "\(calendar.component(.day, from: at)) \(month)"
    }

    // Forge's words are English, whatever language the phone is in.
    private static let weekdays = [
        "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday",
    ]
    private static let months = [
        "January", "February", "March", "April", "May", "June", "July", "August", "September",
        "October", "November", "December",
    ]
}
