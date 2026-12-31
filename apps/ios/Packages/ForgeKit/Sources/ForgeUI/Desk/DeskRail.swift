import Observation
import SwiftUI

/// Where you are in a timeline: its days, a tick for each thing that
/// happened between them, and which of them the page stands at.
@Observable @MainActor
final class RailPlace {
    struct Stop: Hashable {
        /// Of the row it goes to.
        let id: String
        /// None for a tick.
        let day: String?
        let spoken: String
    }

    var stops: [Stop] = [] { didSet { find() } }
    /// How far down each row is in what's seen of the page.
    @ObservationIgnored private var middles: [String: CGFloat] = [:]
    @ObservationIgnored private var scrolled: (share: CGFloat, height: CGFloat) = (0, 0)
    private(set) var current: String?

    func row(_ id: String, isAt middle: CGFloat) {
        middles[id] = middle
        find()
    }

    func page(isAt share: CGFloat, height: CGFloat) {
        scrolled = (share, height)
        find()
    }

    /// The first row of the day the page stands in, which has its name.
    var day: String? {
        guard let at = stops.firstIndex(where: { $0.id == current }) else { return nil }
        return stops[...at].last { $0.day != nil }?.id
    }

    /// The row that's as far down what's seen as the page is scrolled: at
    /// its top that's the first, at its end the last, which never gets to
    /// the top.
    private func find() {
        let line = scrolled.share * scrolled.height
        let near = stops.min {
            abs((middles[$0.id] ?? .infinity) - line) < abs((middles[$1.id] ?? .infinity) - line)
        }
        if near?.id != current { current = near?.id }
    }
}

/// The timeline's own contents at the page's side. It moves along as you
/// scroll, and a click goes there.
struct DeskRail: View {
    let place: RailPlace
    let go: (String) -> Void

    @Environment(\.accessibilityReduceMotion) private var isStill

    var body: some View {
        VStack(alignment: .trailing, spacing: 0) {
            ForEach(place.stops, id: \.id) { stop in
                Button { go(stop.id) } label: { mark(stop, isHere: stop.id == place.current) }
                    .buttonStyle(.plain)
                    .accessibilityLabel(Text(verbatim: stop.spoken))
                    .help(Text(verbatim: stop.spoken))
            }
        }
        .animation(isStill ? nil : Desk.moves, value: place.current)
        .padding(.trailing, Space.l)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text("Days"))
    }

    private func mark(_ stop: RailPlace.Stop, isHere: Bool) -> some View {
        HStack(spacing: Space.s) {
            if let day = stop.day {
                Text(verbatim: day)
                    .type(.footnote)
                    .foregroundStyle(stop.id == place.day ? Paint.text : .muted)
            }
            Capsule()
                .fill(isHere ? Paint.text : .edge)
                .frame(
                    width: isHere ? Desk.tick.here : stop.day == nil ? Desk.tick.small : Desk.tick.day,
                    height: Desk.tick.high)
        }
        .frame(height: stop.day == nil ? Desk.tick.apart : Desk.tick.dayApart)
        .contentShape(.rect)
    }
}

extension EnvironmentValues {
    /// None where a timeline has no rail beside it.
    @Entry var rail: RailPlace?
}

extension View {
    /// Tells the rail where this row is.
    func railed(_ id: String) -> some View { modifier(Railed(id: id)) }

    /// A page with a rail at its side.
    func besideRail() -> some View { modifier(BesideRail()) }
}

private struct Railed: ViewModifier {
    let id: String
    @Environment(\.rail) private var rail

    func body(content: Content) -> some View {
        content
            .id(id)
            .onGeometryChange(for: CGFloat.self) { $0.frame(in: .scrollView).midY } action: {
                rail?.row(id, isAt: $0)
            }
    }
}

private struct BesideRail: ViewModifier {
    private struct Stands: Equatable {
        let share: CGFloat
        let height: CGFloat
    }

    @State private var place = RailPlace()
    @State private var hasRoom = true
    @Environment(\.accessibilityReduceMotion) private var isStill

    func body(content: Content) -> some View {
        ScrollViewReader { page in
            content
                .environment(\.rail, place)
                .onScrollGeometryChange(for: Stands.self) {
                    let height = $0.containerSize.height - $0.contentInsets.top - $0.contentInsets.bottom
                    let most = $0.contentSize.height - height
                    let at = $0.contentOffset.y + $0.contentInsets.top
                    return Stands(share: most > 0 ? min(1, max(0, at / most)) : 0, height: height)
                } action: { _, now in
                    place.page(isAt: now.share, height: now.height)
                }
                .overlay(alignment: .trailing) {
                    if hasRoom, place.stops.count > 1 {
                        DeskRail(place: place) { id in
                            withAnimation(isStill ? nil : Desk.fills) { page.scrollTo(id, anchor: .center) }
                        }
                    }
                }
                .onGeometryChange(for: Bool.self) {
                    $0.size.width >= Desk.page + 2 * Desk.rail
                } action: { hasRoom = $0 }
        }
    }
}
