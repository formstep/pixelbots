import ForgeStore
import ForgeText
import SwiftUI

/// A tab's first screen: under the bar the reach line, then what went wrong,
/// then the list. It says what it needs when it comes and each minute it
/// stays, and draws its times anew as they pass.
struct Page<Content: View>: View {
    let session: Session
    let store: FactoryStore
    let needs: Set<Need>
    /// What forged said of the first read that failed.
    let problem: String?
    @ViewBuilder let content: (Seen) -> Content

    private static var minute: Duration { .seconds(60) }
    /// Often enough that "2 min" isn't late by much.
    private static var tick: TimeInterval { 10 }

    private struct Asks: Hashable {
        let factory: String
        let needs: Set<Need>
    }

    var body: some View {
        TimelineView(.periodic(from: .now, by: Self.tick)) { _ in
            ScrollView {
                list(at: Moment(session.clock.now(), calendar: session.clock.calendar))
            }
        }
        .background(Paint.canvas)
        .refreshable { await session.pull(needs) }
        .task(id: Asks(factory: store.id, needs: needs)) {
            while !Task.isCancelled {
                store.show(needs)
                try? await Task.sleep(for: Self.minute)
            }
        }
    }

    /// The list without its scrolling, which a picture is drawn of.
    func list(at moment: Moment) -> some View {
        LazyVStack(alignment: .leading, spacing: 0) {
            if let reach = session.reach {
                ReachLine(reach: reach, calendar: session.clock.calendar)
            }
            if let problem {
                FailureLine(words: problem) { session.retry(needs) }
            }
            content(Seen(store, at: moment, isAway: session.reach != nil))
        }
        .padding(.horizontal, Space.margin)
    }
}

extension Page {
    init(
        _ session: Session, _ store: FactoryStore, needs: Set<Need>, problems: [String?],
        @ViewBuilder content: @escaping (Seen) -> Content
    ) {
        self.init(
            session: session, store: store, needs: needs,
            problem: problems.compactMap(\.self).first.map(flowing), content: content)
    }
}

/// Where the person is: the tab in front, and what's open on each. Each
/// tab keeps its own place.
@MainActor @Observable
final class Whereabouts {
    var tab = Tabs.bots
    var open: [Tabs: [Place]] = [:]

    func push(_ place: Place) {
        open[tab, default: []].append(place)
    }

    /// Another factory: each tab is at its first screen.
    func startOver() {
        open = [:]
    }
}

/// A row that opens a screen: one button, whole.
struct Opening<Label: View>: View {
    let place: Place?
    /// What VoiceOver reads of it.
    let spoken: String
    @ViewBuilder let label: Label

    /// None only in a picture of a list.
    @Environment(Whereabouts.self) private var whereabouts: Whereabouts?

    var body: some View {
        if let place {
            Button {
                whereabouts?.push(place)
            } label: {
                label
            }
            .buttonStyle(.plain)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(verbatim: spoken))
            .accessibilityAddTraits(.isButton)
        } else {
            label
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(Text(verbatim: spoken))
        }
    }
}
