import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// What goes on in the factory, and its bots (docs/spec-ios.md §5.9).
struct FactoryScreen: View {
    let session: Session
    let store: FactoryStore

    private var needs: Set<Need> {
        store.boardsOfRuns.union([
            .bots, .projects, .runs, .asks, .routines, .usage, .boards,
        ])
    }

    /// Whether each of what the groups are made of is there, or won't come:
    /// a group that came later would push the others down.
    private var isRead: Bool {
        store.runs.isSettled && store.routines.isSettled && store.usage.isSettled
            && store.bots.isSettled && store.projects.isSettled
    }

    private var problems: [String?] {
        [
            store.runs.problem, store.routines.problem, store.usage.problem, store.bots.problem,
            store.projects.problem, store.asks.problem,
        ]
    }

    var body: some View {
        Page(session, store, .factory, needs: needs, problems: problems, isRead: isRead) { _ in
            PageName(.factory)
        } content: { seen in
            groups(seen)
        }
    }

    @ViewBuilder
    private func groups(_ seen: Seen) -> some View {
        let overview = Overview(
            runs: store.runs.value ?? [], routines: store.routines.value,
            usage: store.usage.value, at: seen.moment)
        if overview.groups.isEmpty, store.runs.value != nil {
            if let lead = store.leader.called {
                EmptyLine("Nothing is going on. Tell \(lead) what you want built.")
            } else {
                EmptyLine("Nothing is going on.")
            }
        }
        let isFirst = problems.allSatisfy { $0 == nil }
        ForEach(overview.groups, id: \.kind) { group in
            SectionLabel(
                name: group.kind.rawValue,
                isFirst: isFirst && group.kind == overview.groups[0].kind)
            ForEach(Array(group.lines.enumerated()), id: \.offset) { _, line in
                item(seen.told(line))
            }
            if group.more > 0 {
                more(group)
            }
        }
        if store.routines.value != nil || store.usage.value != nil {
            factory.padding(.top, Space.xxxl)
        }
        bots(seen)
    }

    /// Last, and all of them, in the factory's own order.
    @ViewBuilder
    private func bots(_ seen: Seen) -> some View {
        if let bots = store.bots.value, !bots.isEmpty {
            SectionLabel(name: "Bots")
            ForEach(bots, id: \.id) { bot in
                NameRow(
                    place: .bot(bot.id), lead: seen.lead(of: bot),
                    name: store.leader.shown(bot.id), second: seen.second(of: bot))
            }
        }
    }

    private func item(_ told: Seen.Told) -> some View {
        let spoken = [told.name, told.second?.spoken].compactMap(\.self)
        return Opening(place: told.opens, spoken: spoken.joined(separator: ", ")) {
            Row {
                LeadView(lead: told.lead)
            } main: {
                RowText(
                    title: .numbered(told.number, told.title), second: told.second,
                    titleLines: told.isWhole ? nil : 2)
            } tail: {
            }
        }
    }

    /// What a group leaves out is on the page that lists it all.
    private func more(_ group: Overview.Group) -> some View {
        let isRoutines = group.kind == .next
        let words = "\(group.more) more"
        return Opening(
            place: isRoutines ? .routines : .runs,
            spoken: "\(words), opens \(isRoutines ? "Routines" : "Runs")"
        ) {
            ShowMore(words: words)
        }
    }

    // MARK: The group without a label

    /// It has no label: the page's name says whose these are.
    private var factory: some View {
        VStack(alignment: .leading, spacing: 0) {
            link("Routines", count: store.routines.value.map { "\($0.routines.count)" }, .routines)
            link("Runs", count: nil, .runs)
            if let usage = store.usage.value {
                tokens(TokensToday(usage))
            }
        }
    }

    private func link(_ name: String, count: String?, _ place: Place) -> some View {
        let spoken = [name, count].compactMap(\.self).joined(separator: ", ")
        return Opening(place: place, spoken: spoken) {
            Row(hasLead: false) {
            } main: {
                RowText(title: Text(verbatim: name))
            } tail: {
                if let count { TailText(words: count) }
                Opens()
            }
        }
    }

    private func tokens(_ today: TokensToday) -> some View {
        TokensRow(words: today.words, share: today.share)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Tokens today, \(today.aloud)")
    }
}

/// The day's tokens: the numbers end the name's line, as a count ends the
/// rows over it, and the meter is as wide as both. At the accessibility
/// sizes they go under it.
struct TokensRow: View {
    let words: String
    let share: Double

    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        Row(hasLead: false) {
        } main: {
            if size.isAccessibilitySize {
                RowText(title: Text("Tokens today"))
                Meter(share: share)
                TailText(words: words)
            } else {
                HStack(alignment: .firstTextBaseline, spacing: Space.m) {
                    RowText(title: Text("Tokens today"))
                        .frame(maxWidth: .infinity, alignment: .leading)
                    TailText(words: words)
                }
                Meter(share: share)
            }
        } tail: {
        }
    }
}

/// A count at a row's end.
private struct TailText: View {
    let words: String

    var body: some View {
        Text(verbatim: words)
            .type(.subheadline)
            .foregroundStyle(Paint.muted)
    }
}

private struct Meter: View {
    let share: Double

    var body: some View {
        Capsule()
            .fill(Paint.raised)
            .overlay {
                GeometryReader { space in
                    Capsule()
                        .fill(Paint.muted)
                        .frame(width: space.size.width * share)
                }
            }
            .clipShape(.capsule)
            .frame(height: Fixed.meter)
            // Beside the room a row leaves between its lines, 8 in all.
            .padding(.top, Space.s - Space.xs)
    }
}
