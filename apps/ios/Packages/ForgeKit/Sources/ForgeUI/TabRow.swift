import ForgeStore
import ForgeText
import SwiftUI

/// What the tabs say of what's behind them, on every screen that has them.
struct TabMarks: Equatable {
    /// How many asks stand on the Waiting tab.
    var waiting = 0
    /// Whether something you haven't seen was said in the factory's chat.
    var isNew = false
}

extension TabMarks {
    @MainActor
    init(_ store: FactoryStore?) {
        self.init(
            waiting: store?.waiting ?? 0, isNew: store?.hasNewsInFactorysChat ?? false)
    }
}

extension EnvironmentValues {
    @Entry var tabMarks = TabMarks()
}

extension Tabs {
    /// What its page calls it.
    var name: LocalizedStringKey {
        switch self {
        case .waiting: "Waiting"
        case .projects: "Projects"
        case .bots: "Bots"
        }
    }

    /// Filled when it's the one in front. The bots' is a face, and no symbol.
    func symbol(isChosen: Bool) -> Symbol? {
        switch self {
        case .waiting: isChosen ? .asksChosen : .asks
        case .projects: isChosen ? .projectsChosen : .projects
        case .bots: nil
        }
    }
}

struct TabRow: View {
    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.tabMarks) private var marks

    var body: some View {
        HStack(spacing: Space.l) {
            ForEach(Tabs.allCases, id: \.self) { tab in
                button(tab, isChosen: tab == whereabouts.tab)
            }
        }
        // The capsule doesn't slide, and the count changes at once.
        .animation(nil, value: whereabouts.tab)
        .animation(nil, value: marks)
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(.isTabBar)
    }

    private func button(_ tab: Tabs, isChosen: Bool) -> some View {
        // On its own tab the chat's row has the dot.
        let isNew = tab == .bots && marks.isNew && !isChosen
        let count = tab == .waiting ? marks.waiting : 0
        return Button {
            whereabouts.tap(tab)
        } label: {
            mark(tab, isChosen: isChosen)
                .foregroundStyle(isChosen ? Paint.text : .muted)
                .frame(width: Fixed.tab, height: Space.tap)
                .background(isChosen ? AnyShapeStyle(Paint.raised) : AnyShapeStyle(.clear), in: .capsule)
                .overlay(alignment: .topLeading) {
                    if isNew { Unread().offset(Fixed.tabDot) }
                    if count > 0 { Count(count: count).offset(Fixed.tabCount) }
                }
                .contentShape(.capsule)
        }
        .buttonStyle(.plain)
        .hovered()
        .accessibilityLabel(spoken(tab, count: count, isNew: isNew))
        .accessibilityAddTraits(isChosen ? .isSelected : [])
        .accessibilityShowsLargeContentViewer {
            Label {
                Text(tab.name)
            } icon: {
                mark(tab, isChosen: isChosen)
            }
        }
    }

    private func spoken(_ tab: Tabs, count: Int, isNew: Bool) -> Text {
        let name = Text(tab.name)
        if count > 0 { return Text("\(name), \(count)") }
        return isNew ? Text("\(name), new messages") : name
    }

    /// In the tabs' greys, the face too, and as large at every text size.
    @ViewBuilder
    private func mark(_ tab: Tabs, isChosen: Bool) -> some View {
        if let symbol = tab.symbol(isChosen: isChosen) {
            symbol.drawn(Fixed.tabSymbol).fixedSize()
        } else {
            // The same in every factory, whoever has it there.
            FacePixels(pixels: FaceShape.cat.pixels(), pixel: Pixel.tab).fixedSize()
        }
    }
}

/// How many wait. It grows sideways and never says "9+".
private struct Count: View {
    let count: Int

    var body: some View {
        Text(verbatim: "\(count)")
            .font(Measures(.large).font(.caption))
            .foregroundStyle(Paint.onAccent)
            .padding(.horizontal, Fixed.countSides)
            .frame(minWidth: Fixed.count)
            .frame(height: Fixed.count)
            .background(Paint.accentFill, in: .capsule)
            .fixedSize()
            .dynamicTypeSize(.large)
    }
}

/// Something new in a chat. It isn't amber: it doesn't wait for you.
struct Unread: View {
    var body: some View {
        Circle()
            .fill(Paint.text)
            .frame(width: Fixed.unread, height: Fixed.unread)
    }
}
