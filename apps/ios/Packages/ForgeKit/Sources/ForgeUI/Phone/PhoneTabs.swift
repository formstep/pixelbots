import ForgeStore
import ForgeText
import SwiftUI

/// What the tabs say of what's behind them.
struct TabMarks: Equatable {
    /// How many asks stand on the Waiting tab.
    var waiting = 0
}

extension TabMarks {
    @MainActor
    init(_ store: FactoryStore?) {
        self.init(waiting: store?.waiting ?? 0)
    }
}

extension EnvironmentValues {
    @Entry var tabMarks = TabMarks()
    /// Whether a screen is a tab's first: the tabs stand at its foot. A
    /// pushed screen has none, and the way back instead.
    @Entry var hasTabs = false
}

extension Tabs {
    /// What VoiceOver and the large label call it: the bar shows no words.
    var name: LocalizedStringKey {
        switch self {
        case .chats: "Chats"
        case .waiting: "Waiting"
        case .results: "Results"
        case .activity: "Activity"
        case .used: "Used"
        }
    }

    /// An outline, and the same shape filled when it's the one in front.
    func symbol(isChosen: Bool) -> Symbol {
        switch self {
        case .chats: isChosen ? .chatChosen : .chat
        case .waiting: isChosen ? .asksChosen : .asks
        case .results: isChosen ? .resultsChosen : .results
        case .activity: isChosen ? .activityChosen : .activity
        case .used: isChosen ? .usedChosen : .used
        }
    }
}

/// The five places, at the foot of each one's first screen: symbols alone,
/// with no bar behind them. The one in front is filled and stands on a quiet
/// capsule; the others are grey outlines. It's drawn, so it brings what the
/// system's bar would: a name for VoiceOver, the large label on a long
/// press, 44 points to tap, and a tap on the chosen one goes to its top.
struct PhoneTabs: View {
    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.tabMarks) private var marks

    var body: some View {
        HStack(spacing: 0) {
            ForEach(Tabs.allCases, id: \.self) { tab in
                button(tab, isChosen: tab == whereabouts.tab)
                    .frame(maxWidth: .infinity)
            }
        }
        .padding(.horizontal, Space.l)
        // The capsule doesn't slide, and the count changes at once.
        .animation(nil, value: whereabouts.tab)
        .animation(nil, value: marks)
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(.isTabBar)
    }

    private func button(_ tab: Tabs, isChosen: Bool) -> some View {
        let count = tab == .waiting ? marks.waiting : 0
        return Button {
            whereabouts.tap(tab)
        } label: {
            tab.symbol(isChosen: isChosen).drawn(Fixed.tabSymbol)
                .fixedSize()
                .foregroundStyle(isChosen ? Paint.text : .muted)
                .frame(width: Fixed.tab, height: Space.tap)
                .background(isChosen ? AnyShapeStyle(Paint.raised) : AnyShapeStyle(.clear), in: .capsule)
                .overlay(alignment: .topLeading) {
                    if count > 0 { Count(count: count).offset(Fixed.tabCount) }
                }
                .contentShape(.capsule)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(count > 0 ? Text("\(Text(tab.name)), \(count)") : Text(tab.name))
        .accessibilityAddTraits(isChosen ? .isSelected : [])
        .accessibilityShowsLargeContentViewer {
            Label {
                Text(tab.name)
            } icon: {
                tab.symbol(isChosen: isChosen).drawn(Fixed.tabSymbol)
            }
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
