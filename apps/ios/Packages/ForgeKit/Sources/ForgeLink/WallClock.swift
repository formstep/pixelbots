import Foundation

/// What time it is, and where. The made-up factory has its own.
public struct WallClock: Sendable {
    public var now: @Sendable () -> Date
    public var calendar: Calendar

    public init(calendar: Calendar, now: @escaping @Sendable () -> Date) {
        self.calendar = calendar
        self.now = now
    }

    public static var phone: WallClock {
        WallClock(calendar: .autoupdatingCurrent) { Date() }
    }
}
