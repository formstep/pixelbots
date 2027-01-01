import ForgeText
import SwiftUI

/// The limits beside each other, each a ring that fills as it's used.
struct LimitRings: View {
    let lines: [LimitsPart.Line]

    var body: some View {
        HStack(alignment: .top, spacing: Space.m) {
            ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                VStack(spacing: Space.m) {
                    UsedRing(percent: line.percent, isNearlyUsed: line.standing != nil)
                    VStack(spacing: Space.xs) {
                        Text(verbatim: line.name.prefix(1).uppercased() + line.name.dropFirst())
                            .type(.subheadlineSemibold)
                            .foregroundStyle(Paint.text)
                        // The word says what the ring's color does.
                        Text(verbatim: line.standing?.word ?? line.resets ?? " ")
                            .type(.footnote)
                            .foregroundStyle(line.standing == nil ? Paint.muted : .text)
                        if line.standing != nil, let resets = line.resets {
                            Text(verbatim: resets).type(.footnote).foregroundStyle(Paint.muted)
                        }
                    }
                    .multilineTextAlignment(.center)
                }
                .frame(maxWidth: .infinity, alignment: .top)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(Text(verbatim: line.spoken))
            }
        }
        .padding(.vertical, Space.xl)
    }
}

struct UsedRing: View {
    /// None while nobody knows it.
    let percent: Int?
    let isNearlyUsed: Bool
    /// Small, in the phone's top bar, where the number is a percent without saying so.
    var isInBar = false

    @Environment(\.accessibilityReduceMotion) private var isStill
    @State private var share: Double = 0

    var body: some View {
        let width = isInBar ? Phone.limitLine : Desk.ringLine
        let size = isInBar ? Phone.limit : Desk.ring
        let line = StrokeStyle(lineWidth: width, lineCap: .round)
        ZStack {
            Circle().stroke(Paint.raised, style: line)
            Circle()
                .trim(from: 0, to: share)
                .stroke(isNearlyUsed ? Paint.failed : .accentFill, style: line)
                .rotationEffect(.degrees(-90))
            Text(verbatim: percent.map { isInBar ? "\($0)" : "\($0)%" } ?? "?")
                .type(isInBar ? .caption : .title2)
                .foregroundStyle(Paint.text)
        }
        .padding(width / 2)
        .frame(width: size, height: size)
        .onChange(of: percent, initial: true) {
            withAnimation(isStill ? nil : Desk.fills) { share = min(1, Double(percent ?? 0) / 100) }
        }
    }
}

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
