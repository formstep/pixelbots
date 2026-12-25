import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

// The top bar's two controls, and the title between them. The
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

/// How wide the names in a tab's bar may be. The system doesn't shorten what
/// doesn't fit: it drops the title, or folds all of the bar into one button.
struct BarRoom: Equatable {
    /// The screen's width, and the title's own. None is no title.
    var wide: CGFloat = 0
    var title: CGFloat?

    /// From the screen's edge to the factory's name, and from there to
    /// what's next.
    private static let around = Space.l + 2 * Fixed.barButton + Space.s

    /// The title stays in the middle, and whole unless it'd leave no
    /// button beside it.
    var mostTitle: CGFloat {
        max(wide - 2 * (Self.around + Space.tap), 0)
    }

    /// The factory's name gives way to what else there is.
    var mostFactory: CGFloat {
        let left = title.map { (wide - min($0, mostTitle)) / 2 } ?? wide - Fixed.barMark
        return max(left - Self.around, 0)
    }
}

/// As wide as what's in it, up to a limit.
struct Narrowed: Layout {
    let width: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        subviews.first?.sizeThatFits(limited(proposal)) ?? .zero
    }

    func placeSubviews(
        in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()
    ) {
        subviews.first?.place(at: bounds.origin, proposal: ProposedViewSize(bounds.size))
    }

    private func limited(_ proposal: ProposedViewSize) -> ProposedViewSize {
        ProposedViewSize(width: min(proposal.width ?? width, width), height: proposal.height)
    }
}

/// What stands in the middle of the bar.
enum BarTitle: Hashable {
    /// The lead's spark and name.
    case lead(Spark, String)
    case project(String)
    case words(String)

    /// None where the screen's own head says it.
    init?(_ place: Place) {
        switch place {
        case .project(let name), .chat(let name): self = .project(inALine(name))
        case .card(let number): self = .words("#\(number)")
        case .quiet: self = .words("Quiet projects")
        case .routines: self = .words("Routines")
        case .runs: self = .words("Runs")
        case .old(let bot): self = .words("\(inALine(bot))'s old chat")
        case .message: self = .words("Message")
        case .bot, .run, .routine: return nil
        }
    }

    /// None on the tabs whose page says its own name.
    @MainActor
    init?(_ tab: Tabs, in store: FactoryStore?) {
        guard tab == .lead else { return nil }
        let lead = LeadTab(store)
        if let look = lead.look {
            self = .lead(Spark(look: look), lead.name)
        } else if store?.leader == .nobody {
            self = .project(Leader.everyones)
        } else {
            self = .words(lead.name)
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

    var body: some View {
        // Its parts measure themselves by the size that's set here.
        Parts(title: title)
            .dynamicTypeSize(.large)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(verbatim: title.words))
            .accessibilityAddTraits(.isHeader)
    }
}

private struct Parts: View {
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
    }
}

/// The factory's name, top left: the factories on this Mac, and Settings
/// (docs/spec-ios.md §5.14).
struct FactoryMenu: View {
    let session: Session
    /// The most its label takes.
    let most: CGFloat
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
                Narrowed(width: most) {
                    FactoryLabel(name: name, waitsElsewhere: session.waitsElsewhere)
                }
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
    /// The sign of an ask, and grey: it isn't about what's shown. The amber
    /// one beside it counts this factory's.
    let waitsElsewhere: Bool

    @Environment(\.measures) private var measures

    var body: some View {
        HStack(spacing: Space.xs) {
            Text(verbatim: name)
                .font(measures.font(.body))
                .foregroundStyle(Paint.text)
                .lineLimit(1)
            if waitsElsewhere {
                RoundedRectangle(cornerRadius: Fixed.elsewhereCorner)
                    .fill(Paint.muted)
                    .frame(width: Fixed.elsewhere, height: Fixed.elsewhere)
                    .rotationEffect(.degrees(45))
                    .padding(.horizontal, Fixed.elsewhereRoom)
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
