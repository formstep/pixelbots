import ForgeText
import SwiftUI

/// The days under each other, each a bar as long as what it used.
struct DayBars: View {
    let used: UsedDays

    var body: some View {
        Grid(alignment: .leading, horizontalSpacing: Space.l, verticalSpacing: Space.m) {
            ForEach(used.days, id: \.name) { row($0) }
        }
        .padding(.vertical, Space.m)
    }

    private func row(_ day: UsedDays.Day) -> some View {
        let isToday = day == used.days.first
        return GridRow {
            Text(verbatim: day.name).foregroundStyle(isToday ? Paint.text : .muted)
            bar(day, isToday: isToday)
            Text(verbatim: day.words)
                .foregroundStyle(isToday ? Paint.text : .muted)
                .gridColumnAlignment(.trailing)
        }
        .type(.subheadline)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: day.spoken))
    }

    private func bar(_ day: UsedDays.Day, isToday: Bool) -> some View {
        let share = Double(day.tokens) / Double(used.longest)
        // Today is what counts; the days before are there to compare.
        let paint: Paint = day.tokens > used.most ?? .max ? .failed : isToday ? .accentFill : .edge
        return Capsule()
            .fill(Paint.raised)
            .overlay { Capsule().scale(x: share, anchor: .leading).fill(paint) }
            .clipShape(.capsule)
            .frame(height: Desk.bar)
    }
}
