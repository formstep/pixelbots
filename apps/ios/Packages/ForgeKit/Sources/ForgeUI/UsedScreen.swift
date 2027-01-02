import ForgeStore
import ForgeText
import SwiftUI

/// How much of your limits is used, and what the factory used by day, from
/// its menu (docs/spec-ios.md §5.9). Nothing in it opens anything.
struct UsedScreen: View {
    let session: Session
    let store: FactoryStore
    let tab: Tabs
    var isSheet = false
    @State private var selectedProvider: String?

    @Environment(\.isDesk) private var isDesk

    var body: some View {
        // Said once when both reads failed the same way.
        let shared = store.usage.problem == session.limits.problem ? store.usage.problem : nil
        Page(
            session, store, tab, needs: [.bots, .projects, .runs, .usage],
            writer: Writer(store, .page(from: isDesk ? "from factory" : nil)), problems: [shared], isRead: true,
            hasLead: false, hasPrompt: !isDesk && !isSheet, alsoReads: session.readLimits
        ) { _ in
        } content: { seen in
            let limits = limits(seen, isSaid: shared != nil)
            let isLoading = limits.contains { $0.instead == .loading }
            VStack(alignment: .leading, spacing: 0) {
                ForEach(Array(limits.enumerated()), id: \.offset) { index, part in
                    LimitsView(part: part, isFirst: index == 0, selected: selectedProvider == part.provider)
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
        .task(id: session.reach == nil) { await session.keepLimitsRead() }
        .task(id: session.reach == nil ? store.id : nil) {
            guard isSheet || isDesk else { return }
            selectedProvider = nil
            if session.reach == nil { selectedProvider = await store.selectedProvider() }
        }
    }

    private func limits(_ seen: Seen, isSaid: Bool) -> [LimitsPart] {
        let parts = LimitsPart.all(
            session.limits.value, problem: session.limits.problem, says: isSaid,
            runs: store.runs.value ?? [], isAway: seen.isAway, plainly: !isDesk, at: seen.moment)
        guard let selectedProvider else { return parts }
        return parts.filter { $0.provider == selectedProvider } + parts.filter { $0.provider != selectedProvider }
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
                if !used.facts.isEmpty {
                    Facts(facts: used.facts, isWide: true)
                        .padding(.top, Space.xxxl)
                }
            } else {
                // A phone says how much of a day's share went, and not in what.
                PhoneDays(used: used)
                if let usage = store.usage.value, !used.facts.isEmpty { PhoneToday(usage: usage) }
            }
        } else if !store.usage.isSettled {
            Skeleton(hasLead: false)
        }
    }
}

private struct LimitsView: View {
    let part: LimitsPart
    let isFirst: Bool
    let selected: Bool

    var body: some View {
        SectionLabel(name: part.label, isFirst: isFirst)
        if selected {
            Text("Selected for this factory").type(.footnote).foregroundStyle(Paint.muted)
                .padding(.bottom, Space.s)
        }
        switch part.instead {
        case .loading: Skeleton(hasLead: false)
        case .noLimits(let words): EmptyLine("\(words)")
        case nil: EmptyView()
        }
        if !part.lines.isEmpty {
            LimitBars(part: part)
                .padding(.bottom, Space.m)
        }
        if let note = part.note {
            Text(verbatim: note)
                .type(.subheadline)
                .foregroundStyle(Paint.text)
                .padding(.bottom, Space.xs)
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
}

/// A provider's windows share a scale, regardless of which device reads them.
struct LimitBars: View {
    let part: LimitsPart

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            ForEach(Array(part.lines.enumerated()), id: \.offset) { _, line in
                LimitBar(provider: part.provider, line: line)
            }
        }
        .padding(Space.l)
        .background(Paint.panel, in: .rect(cornerRadius: Corner.field))
    }
}

private struct LimitBar: View {
    let provider: String
    let line: LimitsPart.Line

    private var name: String {
        if provider == "Claude", line.name == "session" { return "5-hour session" }
        return line.name.prefix(1).uppercased() + line.name.dropFirst()
    }

    private var used: String? { line.percent.map { "\($0)% used" } }

    var body: some View {
        let notes = [line.standing?.word, line.resets].compactMap { $0 }
        let spoken = ([name, used].compactMap { $0 } + notes).joined(separator: ", ")
        VStack(alignment: .leading, spacing: Space.s) {
            heading.type(.subheadlineSemibold)
            if let percent = line.percent {
                // The track ends at 100%. Keep the provider's actual reading in the label.
                let share = CGFloat(min(100, max(0, percent))) / 100
                Capsule().fill(Paint.raised)
                    .overlay(alignment: .leading) {
                        if share > 0 {
                            Capsule().scale(x: share, anchor: .leading)
                                .fill(line.standing == nil ? Paint.accentFill : .failed)
                        }
                    }
                    .clipShape(.capsule)
                    .frame(height: Fixed.usageBar)
            }
            if !notes.isEmpty {
                let words = notes.joined(separator: " · ")
                Text(verbatim: words.prefix(1).uppercased() + words.dropFirst())
                    .type(.footnote).foregroundStyle(Paint.muted)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .fixedSize(horizontal: false, vertical: true)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: spoken))
    }

    @ViewBuilder private var heading: some View {
        let label = Text(verbatim: name).foregroundStyle(Paint.text)
        if let used {
            let value = Text(verbatim: used).foregroundStyle(line.standing == nil ? Paint.text : .failed)
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                    label.fixedSize()
                    Spacer(minLength: 0)
                    value.fixedSize()
                }
                VStack(alignment: .leading, spacing: Space.xs) {
                    label
                    value
                }
            }
        } else {
            label
        }
    }
}
