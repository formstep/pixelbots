import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// What goes on in the factory (docs/spec-ios.md §5.9).
struct FactoryScreen: View {
    let session: Session
    let store: FactoryStore

    private var needs: Set<Need> {
        store.boardsOfRuns.union([.bots, .runs, .routines, .usage, .boards])
    }

    /// Whether each of what the groups are made of is there, or won't come:
    /// a group that came later would push the others down.
    private var isRead: Bool {
        store.runs.isSettled && store.routines.isSettled && store.usage.isSettled
            && store.bots.isSettled
    }

    var body: some View {
        page
    }

    var page: Page<some View> {
        let problems = [
            store.runs.problem, store.routines.problem, store.usage.problem, store.bots.problem,
        ]
        return Page(session, store, needs: needs, problems: problems) { seen in
            if isRead {
                groups(seen)
            } else if session.reach == nil {
                Skeleton()
            }
        }
    }

    @ViewBuilder
    private func groups(_ seen: Seen) -> some View {
        let overview = Overview(
            runs: store.runs.value ?? [], routines: store.routines.value,
            usage: store.usage.value, at: seen.moment)
        if overview.groups.isEmpty, store.runs.value != nil {
            EmptyLine("Nothing is going on. Write to a bot to start something.")
        }
        ForEach(overview.groups, id: \.kind) { group in
            heading(group.kind.rawValue, isFirst: group.kind == overview.groups.first?.kind)
            ForEach(Array(group.lines.enumerated()), id: \.offset) { _, line in
                item(seen.told(line))
            }
            if group.more > 0 {
                more(group)
            }
        }
        if store.routines.value != nil || store.usage.value != nil {
            factory(isFirst: false)
        }
    }

    private func heading(_ name: String, isFirst: Bool) -> some View {
        Heading(name: name)
            .padding(.top, isFirst ? Space.s : Space.xxxl)
            .padding(.bottom, Space.xs)
    }

    private func item(_ told: Seen.Told) -> some View {
        let name = told.number.map { "#\($0) \(told.title)" } ?? told.title
        let spoken = [name, told.second?.spoken, told.when].compactMap(\.self)
        return Opening(place: told.opens, spoken: spoken.joined(separator: ", ")) {
            Item(
                title: .numbered(told.number, told.title), second: told.second, when: told.when,
                lines: told.isWhole ? nil : 2
            ) {
                switch told.lead {
                case .symbol(let symbol): LeadSymbol(symbol: symbol, paint: .bad, place: .item)
                case .avatar(let avatar): AvatarView(avatar: avatar)
                case .none: Color.clear
                }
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
            UnderText { ShowMore(words: words) }
        }
    }

    // MARK: The last group

    @ViewBuilder
    private func factory(isFirst: Bool) -> some View {
        heading("Factory", isFirst: isFirst)
        let routines = store.routines.value.map { "\($0.routines.count)" }
        link("Routines", count: routines, .routines)
        link("Runs", count: nil, .runs)
        if let usage = store.usage.value {
            tokens(TokensToday(usage))
        }
    }

    private func link(_ name: String, count: String?, _ place: Place) -> some View {
        let spoken = [name, count].compactMap(\.self).joined(separator: ", ")
        return Opening(place: place, spoken: spoken) {
            Row(hasLead: false, height: Space.tap) {
            } main: {
                Text(verbatim: name)
                    .font(Typeface.body)
                    .foregroundStyle(Paint.text)
            } tail: {
                HStack(spacing: Space.s) {
                    if let count { TailText(words: count) }
                    Opens()
                }
            }
        }
    }

    private func tokens(_ today: TokensToday) -> some View {
        Row(hasLead: false, isLast: true) {
        } main: {
            Text("Tokens today")
                .font(Typeface.body)
                .foregroundStyle(Paint.text)
            Meter(share: today.share)
        } tail: {
            TailText(words: today.words)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Tokens today, \(today.aloud)")
    }
}

/// A count at a row's end.
private struct TailText: View {
    let words: String

    var body: some View {
        Text(verbatim: words)
            .font(Typeface.subheadline)
            .foregroundStyle(Paint.muted)
    }
}

/// Puts something where a row's text starts.
private struct UnderText<Content: View>: View {
    @ViewBuilder let content: Content
    @Environment(\.measures) private var measures

    var body: some View {
        content.padding(.leading, measures.lead + Space.m)
    }
}

private struct Meter: View {
    let share: Double
    private static let height: CGFloat = 6

    var body: some View {
        Capsule()
            .fill(Paint.raised)
            .overlay {
                GeometryReader { space in
                    Rectangle()
                        .fill(Paint.muted)
                        .frame(width: space.size.width * share)
                }
            }
            .clipShape(.capsule)
            .frame(height: Self.height)
            .padding(.top, Space.s)
    }
}
