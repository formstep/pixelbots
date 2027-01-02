import ForgeStore
import ForgeText
import SwiftUI

/// What the tabs say of what's behind them.
struct TabMarks: Equatable {
    /// How many questions wait; their count stands on Chat.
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
    /// Reserves the place for #328's shared question tray. Until then its
    /// button opens the existing read-and-answer pages unchanged.
    @Entry var isLeadHome = false
}

extension Tabs {
    /// What VoiceOver and the large label call it: the bar shows no words.
    var name: LocalizedStringKey {
        switch self {
        case .chats: "Chat"
        case .projects: "Projects"
        case .bots: "Bots"
        }
    }

    /// An outline, and the same shape filled when it's the one in front.
    func symbol(isChosen: Bool) -> Symbol {
        switch self {
        case .chats: isChosen ? .phoneChatChosen : .phoneChat
        case .projects: isChosen ? .projectsChosen : .projects
        // The Bots button draws its pixel face, not this fallback symbol.
        case .bots: .noBot
        }
    }
}

struct TabMove: Equatable {
    let from: Tabs
    let to: Tabs
    let start = Date()

    private func fraction(at date: Date) -> Double {
        min(1, max(0, date.timeIntervalSince(start) / Motion.tabTime))
    }

    /// In tab widths, relative to the new selection.
    func offset(at date: Date) -> CGFloat {
        guard let old = Tabs.allCases.firstIndex(of: from),
              let new = Tabs.allCases.firstIndex(of: to) else { return 0 }
        let remaining = 1 - fraction(at: date)
        return CGFloat(old - new) * remaining * remaining * remaining
    }

    func scale(at date: Date) -> CGFloat {
        1 + Motion.tabLift * sin(.pi * fraction(at: date))
    }
}

/// The three places, at the foot of each one's first screen: symbols alone,
/// with no bar behind them. The one in front is filled and stands on a quiet
/// capsule; the others are grey outlines. It's drawn, so it brings what the
/// system's bar would: a name for VoiceOver, the large label on a long
/// press, 44 points to tap, and a tap on the chosen one goes to its top.
struct PhoneTabs: View {
    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.tabMarks) private var marks

    @Environment(\.accessibilityReduceMotion) private var isStill

    var body: some View {
        let move = isStill ? nil : whereabouts.tabMove
        TimelineView(.animation(paused: move == nil)) { frame in
            HStack(spacing: 0) {
                ForEach(Tabs.allCases, id: \.self) { tab in
                    let chosen = tab == whereabouts.tab
                    button(tab, isChosen: chosen, scale: chosen ? move?.scale(at: frame.date) ?? 1 : 1)
                        .frame(maxWidth: .infinity)
                }
            }
            .background {
                GeometryReader { bar in
                    let cell = bar.size.width / CGFloat(Tabs.allCases.count)
                    let index = Tabs.allCases.firstIndex(of: whereabouts.tab) ?? 0
                    let shift = move?.offset(at: frame.date) ?? 0
                    Color.clear
                        .frame(width: Fixed.tab, height: Space.tap)
                        .modifier(ControlGlass(shape: Capsule()))
                        .frame(width: cell)
                        .offset(x: cell * (CGFloat(index) + shift))
                }
                .allowsHitTesting(false)
                .accessibilityHidden(true)
            }
        }
        .task(id: whereabouts.tabMove) {
            guard let active = whereabouts.tabMove else { return }
            try? await Task.sleep(for: .seconds(Motion.tabTime))
            if !Task.isCancelled { whereabouts.finish(active) }
        }
        .padding(.horizontal, Space.l)
        .animation(nil, value: marks)
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(.isTabBar)
    }

    private func button(_ tab: Tabs, isChosen: Bool, scale: CGFloat) -> some View {
        let count = tab == .chats ? marks.waiting : 0
        return Button {
            whereabouts.tap(tab, animated: !isStill)
        } label: {
            PhoneTabIcon(tab: tab, isChosen: isChosen)
                .fixedSize()
                .scaleEffect(scale)
                .foregroundStyle(isChosen ? Paint.text : .muted)
                .frame(width: Fixed.tab, height: Space.tap)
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
                PhoneTabIcon(tab: tab, isChosen: isChosen)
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
