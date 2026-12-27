import ForgeText
import SwiftUI

extension EnvironmentValues {
    /// Whether the Mac isn't reached: nobody knows then what a bot does, and
    /// its face stands still.
    @Entry var isMacAway = false
}

/// Draws a bot's face with its eyes as they are now: open, or while
/// `isLooking` one closed and then the other. It's always still with Reduce
/// Motion and while the Mac is away.
struct Looking<Content: View>: View {
    let isLooking: Bool
    @ViewBuilder let content: (Eyes) -> Content

    @Environment(\.accessibilityReduceMotion) private var isStill
    @Environment(\.isMacAway) private var isAway

    var body: some View {
        let looks = isLooking && !isStill && !isAway
        // One view for both, so that a face which stops isn't faded into
        // another by what changes with it.
        TimelineView(LookingTimes(isLooking: looks)) { context in
            content(looks ? Eyes(at: context.date) : .open)
        }
    }
}

/// When a looking face changes: at the same moments for every face, whenever
/// it came on screen, so that all look in step. A still one never does.
struct LookingTimes: TimelineSchedule {
    let isLooking: Bool

    func entries(from start: Date, mode: Mode) -> AnyIterator<Date> {
        let first = Self.step(at: start)
        var next: Int? = 0
        return AnyIterator {
            guard let at = next else { return nil }
            next = isLooking ? at + 1 : nil
            guard at > 0 else { return start }
            return Date(timeIntervalSinceReferenceDate: Double(first + at) * Motion.look)
        }
    }

    /// How many steps there were before `date`. The start of one, which is
    /// rounded, is in it.
    static func step(at date: Date) -> Int {
        let early = Motion.look / 1_000
        return Int(((date.timeIntervalSinceReferenceDate + early) / Motion.look).rounded(.down))
    }
}

extension Eyes {
    private static let turn: [Eyes] = [.open, .leftClosed, .open, .rightClosed]

    init(at date: Date) {
        let count = Self.turn.count
        self = Self.turn[(LookingTimes.step(at: date) % count + count) % count]
    }
}
