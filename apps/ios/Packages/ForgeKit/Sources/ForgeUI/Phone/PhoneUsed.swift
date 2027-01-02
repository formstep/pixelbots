import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// Days on Used today, which is reached from the menu, not a tab.
struct PhoneDays: View {
    let used: UsedDays

    var body: some View {
        Grid(alignment: .leading, horizontalSpacing: Space.m, verticalSpacing: Space.l) {
            ForEach(used.days, id: \.name) { row($0) }
        }
        .padding(.vertical, Space.m)
    }

    private func row(_ day: UsedDays.Day) -> some View {
        let isToday = day == used.days.first
        let share = used.most.map { Int((Double(day.tokens) / Double(max($0, 1)) * 100).rounded()) }
        return GridRow {
            Text(verbatim: day.name).foregroundStyle(isToday ? Paint.text : .muted)
                .accessibilityLabel(Text(verbatim: share.map { "\(day.name), \($0) percent of a day's share" } ?? day.name))
            bar(day, isToday: isToday).accessibilityHidden(true)
            if let share {
                Text(verbatim: "\(share)%")
                    .foregroundStyle(isToday ? Paint.text : .muted)
                    .gridColumnAlignment(.trailing).accessibilityHidden(true)
            }
        }
        .type(.subheadline)
    }

    private func bar(_ day: UsedDays.Day, isToday: Bool) -> some View {
        let share = Double(day.tokens) / Double(used.longest)
        let paint: Paint = day.tokens > used.most ?? .max ? .failed : isToday ? .accentFill : .edge
        return Capsule().fill(Paint.raised)
            .overlay { Capsule().scale(x: share, anchor: .leading).fill(paint) }
            .clipShape(.capsule).frame(height: Fixed.usageBar)
    }
}

struct PhoneToday: View {
    let usage: UsageSummary

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xs) {
            ForEach(Self.words(usage), id: \.self) { words in
                Text(verbatim: words).type(.subheadline).foregroundStyle(Paint.muted)
            }
        }
        .padding(.top, Space.xl)
    }

    nonisolated static func words(_ usage: UsageSummary) -> [String] {
        let answered = usage.answeredInMs.map { lasted(ms: $0) }
        let needed = switch usage.asks {
        case ..<1: "The bots didn't need you today."
        case 1: "The bots needed you once today." + (answered.map { " You answered in \($0)." } ?? "")
        default: "The bots needed you \(usage.asks) times today." + (answered.map { " You answered in \($0) on average." } ?? "")
        }
        let wrong = switch usage.failed {
        case ..<1: "Nothing went wrong today."
        case 1: "1 thing went wrong today."
        default: "\(usage.failed) things went wrong today."
        }
        return [needed, wrong]
    }
}
