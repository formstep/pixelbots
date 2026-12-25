import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

// The top bar's two controls, and a pushed screen's title between them. The
// bar is the system's, and like its own buttons they don't grow with the
// text: a long press shows the controls large.

/// `◆ 4`, top right: what waits for you in this factory. Its place is empty
/// when nothing does.
struct WaitingMark: View {
    let count: Int
    let open: () -> Void

    var body: some View {
        Button(action: open) {
            WaitingLabel(count: count)
                .dynamicTypeSize(.large)
        }
        .accessibilityLabel(Text(verbatim: waitForYou(count)))
        .accessibilityShowsLargeContentViewer {
            Label {
                Text(verbatim: waitForYou(count))
            } icon: {
                Symbol.asks.image
            }
        }
    }
}

struct WaitingLabel: View {
    let count: Int

    @Environment(\.measures) private var measures

    var body: some View {
        HStack(spacing: Space.xs) {
            Symbol.asks.image
                .font(Symbol.asks.font(beside: .headline, measures))
                .foregroundStyle(Paint.accentFill)
            Text(verbatim: "\(count)")
                .font(measures.font(.headline))
                .foregroundStyle(Paint.text)
        }
    }
}

/// What stands in the middle of a pushed screen's bar.
enum BarTitle: Hashable {
    /// The lead's spark and name.
    case lead(Spark, String)
    case project(String)
    case words(String)

    /// None where the screen's own head says it.
    @MainActor
    init?(_ place: Place, in store: FactoryStore) {
        switch place {
        case .lead:
            switch store.leader {
            case .bot(let lead):
                let look = Sparks(bots: (store.bots.value ?? []).map(\.id))[lead.id]
                self = .lead(Spark(look: look), inALine(lead.name))
            case .unknown: self = .words("The lead")
            case .nobody: self = .project(Leader.everyones)
            }
        case .project(let name): self = .project(inALine(name))
        case .card(let number): self = .words("#\(number)")
        case .quiet: self = .words("Quiet projects")
        case .routines: self = .words("Routines")
        case .runs: self = .words("Runs")
        case .bot, .run, .routine: return nil
        }
    }

    /// Without its mark, which VoiceOver passes over.
    var words: String {
        switch self {
        case .lead(_, let words), .project(let words), .words(let words): words
        }
    }
}

struct BarTitleView: View {
    let title: BarTitle

    @Environment(\.measures) private var measures

    var body: some View {
        HStack(spacing: Space.xs) {
            switch title {
            case .lead(let spark, _):
                Text(verbatim: String(spark.shown(at: .now, isStill: true)))
                    .font(measures.spark(beside: .headline))
                    .foregroundStyle(spark.paint)
            case .project:
                Symbol.project.image
                    .font(Symbol.project.font(beside: .headline, measures))
                    .foregroundStyle(Paint.muted)
            case .words: EmptyView()
            }
            Text(verbatim: title.words)
                .font(measures.font(.headline))
                .foregroundStyle(Paint.text)
        }
        .lineLimit(1)
        .dynamicTypeSize(.large)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: title.words))
        .accessibilityAddTraits(.isHeader)
    }
}

/// The factory's name, top left: the factories on this Mac, and Settings
/// (docs/spec-ios.md §5.14).
struct FactoryMenu: View {
    let session: Session
    let openSettings: () -> Void

    var body: some View {
        if let shown = session.shownFactory {
            let name = inALine(shown.name)
            Menu {
                ForEach(session.factories.value ?? [], id: \.id) { factory in
                    row(factory, isShown: factory.id == shown.id)
                }
                Divider()
                Button(action: openSettings) {
                    Label {
                        Text("Settings")
                    } icon: {
                        Symbol.settings.image
                    }
                }
            } label: {
                FactoryLabel(name: name, waitsElsewhere: session.waitsElsewhere)
                    .dynamicTypeSize(.large)
            }
            .accessibilityLabel(
                Text(verbatim: Self.spoken(name, waitsElsewhere: session.waitsElsewhere))
            )
            .accessibilityShowsLargeContentViewer {
                Text(verbatim: name)
            }
        }
    }

    private func row(_ factory: FactorySummary, isShown: Bool) -> some View {
        let isChosen = Binding(get: { isShown }, set: { _ in session.choose(factory.id) })
        return Toggle(isOn: isChosen) {
            Text(verbatim: inALine(factory.name))
            if let under = Self.under(factory, waiting: session.stores[factory.id]?.waiting ?? 0) {
                Text(verbatim: under)
            }
            if factory.standing?.mark == .warns {
                Symbol.warns.image
            }
        }
    }

    /// What stands under a factory's name: what's wrong with it, or what
    /// waits there.
    static func under(_ factory: FactorySummary, waiting: Int) -> String? {
        factory.standing?.word ?? (waiting > 0 ? waitForYou(waiting) : nil)
    }

    static func spoken(_ name: String, waitsElsewhere: Bool) -> String {
        let elsewhere = waitsElsewhere ? ", asks wait in another factory" : ""
        return "Factory \(name)\(elsewhere). Factories and settings"
    }
}

struct FactoryLabel: View {
    let name: String
    /// A dot, and not the Waiting mark's diamond, which counts this
    /// factory's.
    let waitsElsewhere: Bool

    @Environment(\.measures) private var measures

    var body: some View {
        HStack(spacing: Space.xs) {
            Text(verbatim: name)
                .font(measures.font(.body))
                .foregroundStyle(Paint.text)
                .lineLimit(1)
            if waitsElsewhere {
                Circle()
                    .fill(Paint.text)
                    .frame(width: Fixed.elsewhere, height: Fixed.elsewhere)
            }
            Symbol.menu.image
                .font(Symbol.menu.font(beside: .headline, measures))
                .foregroundStyle(Paint.muted)
        }
    }
}

extension FactorySummary {
    fileprivate var standing: Standing? {
        Standing.of(factory: self)
    }
}
