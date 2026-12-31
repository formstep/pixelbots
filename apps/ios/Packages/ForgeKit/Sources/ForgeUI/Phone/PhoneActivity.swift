import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// Activity on a phone: who works now, and what happened, day by day, on one
/// line down the page, as the Mac app tells it. Nothing of how the bots work.
struct PhoneActivity: View {
    let store: FactoryStore
    let seen: Seen

    var body: some View {
        let days = seen.timeline(of: store.runs.value ?? [])
        if store.overview(at: seen.moment).isSpent {
            Text("Today's allowance is used. Nothing more starts by itself today.")
                .type(.subheadline)
                .foregroundStyle(Paint.text)
                .padding(.bottom, Space.l)
        }
        if days.isEmpty, store.runs.value != nil {
            if let lead = store.leader.called {
                EmptyLine("Nothing has happened yet. Tell \(lead) what you want built.")
            } else {
                EmptyLine("Nothing has happened yet.")
            }
        }
        ForEach(days, id: \.name) { day in
            SectionLabel(name: day.name, isFirst: day.name == days.first?.name)
            VStack(alignment: .leading, spacing: 0) {
                ForEach(day.moments, id: \.id) { moment in
                    PhoneMoment(
                        moment: moment, look: seen.looks[moment.bot],
                        isLast: moment.id == day.moments.last?.id)
                }
            }
        }
    }
}

/// When, who, and in one sentence what: the time, the face, `reviewer
/// finished Refund a part of an order`. A line joins a day's faces.
private struct PhoneMoment: View {
    let moment: Moments
    let look: Look?
    let isLast: Bool

    @Environment(\.measures) private var measures

    /// The room of the time before the faces.
    private static let clock: CGFloat = 40

    var body: some View {
        Opening(place: moment.place, spoken: moment.spoken + (moment.outcome.map { ". \($0)" } ?? "")) {
            HStack(alignment: .top, spacing: Space.m) {
                Text(verbatim: moment.time)
                    .type(.footnote)
                    .foregroundStyle(Paint.muted)
                    .frame(width: Self.clock, alignment: .leading)
                    .frame(minHeight: Space.lead)
                FaceView(look: look, pixel: Pixel.row, works: moment.isNow, isSquare: true)
                    .frame(width: Space.lead, height: Space.lead)
                VStack(alignment: .leading, spacing: Space.xs) {
                    sentence.type(.subheadline)
                    if let under = moment.outcome {
                        Text(verbatim: under)
                            .type(.footnote)
                            .foregroundStyle(Paint.muted)
                            .lineLimit(2)
                    }
                }
                // Its first line stands level with the time and the middle of
                // the face.
                .padding(.top, (Space.lead - measures.subheadline.line) / 2)
                .multilineTextAlignment(.leading)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .padding(.vertical, Space.s)
            .background(alignment: .topLeading) {
                if !isLast {
                    Rectangle()
                        .fill(Paint.raised)
                        .frame(width: Phone.line)
                        .padding(.top, Space.s + Space.lead + Space.xs)
                        .padding(.bottom, -Space.s + Space.xs)
                        .padding(.leading, Self.clock + Space.m + Space.lead / 2 - Phone.line / 2)
                }
            }
            .contentShape(.rect)
        }
    }

    private var sentence: Text {
        let who = Text(verbatim: "\(moment.bot) \(moment.does)").foregroundStyle(Paint.muted)
        let what = Text(verbatim: moment.about).foregroundStyle(Paint.text).fontWeight(.semibold)
        return Text("\(who) \(what)")
    }
}

/// The days under each other, each a bar as long as what it used, and how
/// much of a day's share that was.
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
        // A row's modifiers go to each of its cells: the name says all three.
        return GridRow {
            Text(verbatim: day.name).foregroundStyle(isToday ? Paint.text : .muted)
                .accessibilityLabel(
                    Text(verbatim: share.map { "\(day.name), \($0) percent of a day's share" } ?? day.name))
            bar(day, isToday: isToday).accessibilityHidden(true)
            if let share {
                Text(verbatim: "\(share)%")
                    .foregroundStyle(isToday ? Paint.text : .muted)
                    .gridColumnAlignment(.trailing)
                    .accessibilityHidden(true)
            }
        }
        .type(.subheadline)
    }

    private func bar(_ day: UsedDays.Day, isToday: Bool) -> some View {
        let share = Double(day.tokens) / Double(used.longest)
        let paint: Paint = day.tokens > used.most ?? .max ? .failed : isToday ? .accentFill : .edge
        return Capsule()
            .fill(Paint.raised)
            .overlay { Capsule().scale(x: share, anchor: .leading).fill(paint) }
            .clipShape(.capsule)
            .frame(height: Phone.ringLine)
    }
}

/// How often the bots needed you today, and what went wrong, each in a
/// sentence.
struct PhoneToday: View {
    let usage: UsageSummary

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xs) {
            ForEach(Self.words(usage), id: \.self) { words in
                Text(verbatim: words)
                    .type(.subheadline)
                    .foregroundStyle(Paint.muted)
            }
        }
        .padding(.top, Space.xl)
    }

    nonisolated static func words(_ usage: UsageSummary) -> [String] {
        let answered = usage.answeredInMs.map { lasted(ms: $0) }
        let needed =
            switch usage.asks {
            case ..<1: "The bots didn't need you today."
            case 1: "The bots needed you once today." + (answered.map { " You answered in \($0)." } ?? "")
            default:
                "The bots needed you \(usage.asks) times today."
                    + (answered.map { " You answered in \($0) on average." } ?? "")
            }
        let wrong =
            switch usage.failed {
            case ..<1: "Nothing went wrong today."
            case 1: "1 thing went wrong today."
            default: "\(usage.failed) things went wrong today."
            }
        return [needed, wrong]
    }
}
