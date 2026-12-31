import ForgeStore
import ForgeText
import SwiftUI

/// How much of your limits is used, and what the factory used by day, from
/// its menu (docs/spec-ios.md §5.9). Nothing in it opens anything.
struct UsedScreen: View {
    let session: Session
    let store: FactoryStore
    let tab: Tabs

    /// How long until the Mac is asked again: while it's at its first read or
    /// wasn't reached yet, and then.
    private static let soon: Duration = .seconds(2)
    private static let later: Duration = .seconds(60)

    @Environment(\.isDesk) private var isDesk

    var body: some View {
        // Said once when both reads failed the same way.
        let shared = store.usage.problem == session.limits.problem ? store.usage.problem : nil
        Page(
            session, store, tab, needs: [.bots, .projects, .runs, .usage],
            writer: Writer(store, .page(from: "from factory")), problems: [shared], isRead: true, hasPrompt: !isDesk,
            alsoReads: session.readLimits
        ) { _ in
        } content: { seen in
            let limits = limits(seen, isSaid: shared != nil)
            let isLoading = limits.contains { $0.instead == .loading }
            VStack(alignment: .leading, spacing: 0) {
                ForEach(Array(limits.enumerated()), id: \.offset) { index, part in
                    LimitsView(part: part, isFirst: index == 0)
                }
                // Until the first part is there, it's what's on its way.
                if store.usage.isSettled || !isLoading && !seen.isAway {
                    days(seen, isSaid: shared != nil, isFirst: limits.isEmpty)
                }
            }
            .animation(Motion.fade, value: isLoading)
            .animation(Motion.fade, value: store.usage.isSettled)
        }
        // Anew once the Mac is reached again.
        .task(id: session.reach == nil, keepLimitsRead)
    }

    private func keepLimitsRead() async {
        while !Task.isCancelled {
            await session.readLimits()
            try? await Task.sleep(for: isComing ? Self.soon : Self.later)
        }
    }

    /// Whether the limits are there in a moment.
    private var isComing: Bool {
        session.limits.value?.isComing ?? (session.limits.problem == nil)
    }

    private func limits(_ seen: Seen, isSaid: Bool) -> [LimitsPart] {
        LimitsPart.all(
            session.limits.value, problem: session.limits.problem, says: isSaid,
            runs: store.runs.value ?? [], isAway: seen.isAway, at: seen.moment)
    }

    @ViewBuilder
    private func days(_ seen: Seen, isSaid: Bool, isFirst: Bool) -> some View {
        let used = store.usage.value.map { UsedDays($0, at: seen.moment) }
        let problem = isSaid ? nil : store.usage.problem
        if used != nil || problem != nil || !store.usage.isSettled {
            SectionLabel(name: "Used in this factory", isFirst: isFirst)
        }
        if let problem {
            FailureLine(words: flowing(problem)) { session.retry([.usage]) }
        }
        if let used {
            if isDesk {
                DayBars(used: used)
            } else {
                ForEach(used.days, id: \.name) { day in
                    ValueRow(name: day.name, value: day.words, spoken: day.spoken)
                }
            }
            if !used.facts.isEmpty {
                Facts(facts: used.facts, isWide: true)
                    .padding(.top, Space.xxxl)
            }
        } else if !store.usage.isSettled {
            Skeleton(hasLead: false)
        }
    }
}

private struct LimitsView: View {
    let part: LimitsPart
    let isFirst: Bool

    @Environment(\.isDesk) private var isDesk

    var body: some View {
        SectionLabel(name: part.label, isFirst: isFirst)
        switch part.instead {
        case .loading: Skeleton(hasLead: false)
        case .noLimits(let words): EmptyLine("\(words)")
        case nil: EmptyView()
        }
        if isDesk {
            LimitRings(lines: part.lines)
        } else {
            ForEach(Array(part.lines.enumerated()), id: \.offset) { _, line in
                ValueRow(
                    name: line.name, second: second(line), value: line.percent.map { "\($0)%" },
                    spoken: line.spoken)
            }
        }
        if let note = part.note {
            Text(verbatim: note)
                .type(.subheadline)
                .foregroundStyle(Paint.text)
        }
        if let failure = part.failure {
            FailureLine(words: failure)
        }
        if let about = part.about {
            Text(verbatim: about)
                .type(.footnote)
                .foregroundStyle(Paint.muted)
        }
    }

    private func second(_ line: LimitsPart.Line) -> SecondLine? {
        let second = SecondLine(
            line.standing.map(SecondLine.Part.status), line.resets.map(SecondLine.Part.words))
        return second.parts.isEmpty ? nil : second
    }
}

/// A row that says how much: what, and a number at its end.
private struct ValueRow: View {
    let name: String
    var second: SecondLine?
    let value: String?
    let spoken: String

    var body: some View {
        Row(hasLead: false) {
        } main: {
            RowText(title: Text(verbatim: name), second: second)
        } tail: {
            if let value {
                Text(verbatim: value)
                    .type(.body)
                    .foregroundStyle(Paint.text)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: spoken))
    }
}
