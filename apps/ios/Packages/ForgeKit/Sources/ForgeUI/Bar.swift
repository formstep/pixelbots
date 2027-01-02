import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

// The top bar's one control, and the title. The bar is the system's, and like
// its own buttons they don't grow with the text: a long press shows the
// control large. Nothing stands at its trailing side: what waits has a tab.

/// How wide the factory's name in a bar may be. The system doesn't shorten
/// what doesn't fit: it folds all of the bar into one button.
enum BarRoom {
    static func mostFactory(wide: CGFloat) -> CGFloat {
        max(wide - 2 * (Space.l + Fixed.barButton), 0)
    }
}

/// As wide as what's in it, up to a limit.
struct Narrowed: Layout {
    var width = CGFloat.infinity
    /// How much of the room it's offered it may take.
    var share: CGFloat = 1

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        subviews.first?.sizeThatFits(limited(proposal)) ?? .zero
    }

    func placeSubviews(
        in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()
    ) {
        subviews.first?.place(at: bounds.origin, proposal: ProposedViewSize(bounds.size))
    }

    private func limited(_ proposal: ProposedViewSize) -> ProposedViewSize {
        ProposedViewSize(
            width: min((proposal.width ?? width) * share, width), height: proposal.height)
    }
}

/// What stands in the middle of a pushed screen's bar. None where the
/// screen's own head says it.
func barTitle(_ place: Place, factory: String) -> String? {
    switch place {
    #if os(macOS)
    case .file(_, let name): inALine(name)
    case .document: "File"
    case .botDetail(_, let detail): detail.rawValue
    #endif
    case .project(let name), .chat(let name), .next(let name), .projectResults(let name): inALine(name)
    case .factorysChat: inALine(factory)
    case .conversation: "Chat"
    case .card(let number), .originalCard(let number), .asked(let number): "#\(number)"
    case .ask: nil
    case .questions: "Questions"
    case .quiet: "Quiet projects"
    case .activity: "Activity"
    case .used: "Used"
    case .routines: "Routines"
    case .runs: "Runs"
    case .old(let bot): "\(inALine(bot))'s old chat"
    case .message: "Message"
    case .bot, .run, .routine: nil
    }
}

/// The phone's work and full-request pages name the work, not its number.
@MainActor func phoneBarTitle(_ place: Place, store: FactoryStore?, factory: String) -> String? {
    switch place {
    case .asked(let number): store?[card: number].value.map { inALine($0.card.title) } ?? "What was asked"
    case .card(let number), .originalCard(let number): store?[card: number].value.map { inALine($0.card.title) } ?? ""
    default: barTitle(place, factory: factory)
    }
}

struct BarTitleView: View {
    let title: String

    var body: some View {
        // It measures itself by the size that's set here.
        Words(title: title)
            .dynamicTypeSize(.large)
            .accessibilityAddTraits(.isHeader)
    }

    private struct Words: View {
        let title: String

        @Environment(\.measures) private var measures

        var body: some View {
            Text(verbatim: title)
                .font(measures.font(.headline))
                .foregroundStyle(Paint.text)
                .lineLimit(1)
        }
    }
}

/// The way to another pairing, from a factory whose Mac doesn't answer.
struct PairAgain {
    /// The Mac this phone is paired with.
    let mac: String
    let act: () -> Void
}

/// The factory's name, top left: the factories on this Mac, and Settings
/// (docs/spec-ios.md §5.14).
struct FactoryMenu: View {
    let session: Session
    let pairAgain: PairAgain?
    /// The most its label takes.
    let most: CGFloat
    let openSettings: () -> Void

    var body: some View {
        let pairAgain = Self.offers(pairAgain, session.reach)
        if let shown = session.shownFactory {
            let name = inALine(shown.name)
            Menu {
                Section {
                    ForEach(session.factories.value ?? [], id: \.id) { factory in
                        row(factory, isShown: factory.id == shown.id)
                    }
                }
                Section {
                    item("Settings", .settings, act: openSettings)
                }
                if let pairAgain { Section { row(pairAgain) } }
            } label: {
                label(name, waitsElsewhere: session.waitsElsewhere)
            }
            .accessibilityLabel(
                Text(
                    verbatim: Self.spoken(
                        name, waitsElsewhere: session.waitsElsewhere, pairsAgain: pairAgain != nil))
            )
            .accessibilityShowsLargeContentViewer {
                Text(verbatim: name)
            }
        } else if let pairAgain {
            // The Mac hasn't said yet which factories it has.
            let mac = inALine(pairAgain.mac)
            Menu {
                row(pairAgain)
            } label: {
                label(mac, waitsElsewhere: false)
            }
            .accessibilityLabel(Text(verbatim: "\(mac). Pair again"))
            .accessibilityShowsLargeContentViewer {
                Text(verbatim: mac)
            }
        }
    }

    /// Only while the Mac isn't connected. One that removed its last phone
    /// has left the relay, which looks the same as one that sleeps.
    static func offers(_ pairAgain: PairAgain?, _ reach: Reach?) -> PairAgain? {
        reach?.kind == .macAway ? pairAgain : nil
    }

    private func row(_ pairAgain: PairAgain) -> some View {
        item("Pair again", .pairAgain, act: pairAgain.act)
    }

    private func label(_ name: String, waitsElsewhere: Bool) -> some View {
        Narrowed(width: most) {
            FactoryLabel(name: name, waitsElsewhere: waitsElsewhere)
        }
        .dynamicTypeSize(.large)
    }

    private func item(
        _ name: LocalizedStringKey, _ symbol: SystemSymbol, act: @escaping () -> Void
    ) -> some View {
        Button(action: act) {
            Text(name)
            symbol.image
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
                SystemSymbol.warns.image
            }
        }
    }

    /// What stands under a factory's name: what's wrong with it, or what
    /// waits there.
    static func under(_ factory: FactorySummary, waiting: Int) -> String? {
        factory.standing?.word ?? (waiting > 0 ? waitForYou(waiting) : nil)
    }

    static func spoken(_ name: String, waitsElsewhere: Bool, pairsAgain: Bool = false) -> String {
        let elsewhere = waitsElsewhere ? ", asks wait in another factory" : ""
        var holds = ["Factories", "settings"]
        if pairsAgain { holds.append("pairing again") }
        let last = holds.removeLast()
        return "Factory \(name)\(elsewhere). \(holds.joined(separator: ", ")) and \(last)"
    }
}

struct FactoryLabel: View {
    let name: String
    /// The sign of an ask, and grey: it isn't about what's shown. The amber
    /// count is this factory's.
    let waitsElsewhere: Bool

    @Environment(\.measures) private var measures

    var body: some View {
        HStack(spacing: Space.xs) {
            Text(verbatim: name)
                .font(measures.font(.body))
                .foregroundStyle(Paint.text)
                .lineLimit(1)
            if waitsElsewhere {
                Symbol.asks.drawn(Fixed.elsewhere)
                    .foregroundStyle(Paint.muted)
            }
            Symbol.menu.drawn(beside: .headline, measures)
                .foregroundStyle(Paint.muted)
        }
    }
}

extension FactorySummary {
    fileprivate var standing: Standing? {
        Standing.of(factory: self)
    }
}
