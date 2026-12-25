import ForgeStore
import ForgeText
import SwiftUI

/// What the first tab says of the lead, whose chat it is.
struct LeadTab: Equatable {
    /// `Travis`, or what stands for a name.
    var name = Self.unknown
    /// None before the lead is known, and in a factory without one: then
    /// two bubbles stand for the spark.
    var look: Look?
    /// Whether it wrote something you haven't seen.
    var isNew = false

    /// What it's called alone, until its name is known.
    static let unknown = "The lead"
}

extension LeadTab {
    @MainActor
    init(_ store: FactoryStore?) {
        guard let store else { return }
        isNew = store.hasNewsInLeadsChat
        switch store.leader {
        case .unknown: break
        case .nobody: name = "#\(Leader.everyones)"
        case .bot(let lead):
            name = inALine(lead.name)
            look = Sparks(bots: (store.bots.value ?? []).map(\.id))[lead.id]
        }
    }
}

extension EnvironmentValues {
    @Entry var leadTab = LeadTab()
}

extension Tabs {
    /// What a tab is called, by its page's name or by the lead's.
    func name(_ lead: LeadTab) -> String {
        switch self {
        case .lead: lead.name
        case .projects: "Projects"
        case .factory: "Factory"
        }
    }

    /// Filled when it's the one in front. The lead's is its spark, once
    /// that's known.
    func symbol(isChosen: Bool) -> Symbol {
        switch self {
        case .lead: isChosen ? .chatChosen : .chat
        case .projects: isChosen ? .projectsChosen : .projects
        case .factory: isChosen ? .factoryChosen : .factory
        }
    }
}

struct TabRow: View {
    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.leadTab) private var lead

    var body: some View {
        HStack(spacing: Space.l) {
            ForEach(Tabs.allCases, id: \.self) { tab in
                button(tab, isChosen: tab == whereabouts.tab)
            }
        }
        // The capsule doesn't slide.
        .animation(nil, value: whereabouts.tab)
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(.isTabBar)
    }

    private func button(_ tab: Tabs, isChosen: Bool) -> some View {
        // What's new in the chat in front is in view.
        let isNew = tab == .lead && lead.isNew && !isChosen
        let name = tab.name(lead)
        return Button {
            whereabouts.tap(tab)
        } label: {
            mark(tab, isChosen: isChosen)
                .foregroundStyle(isChosen ? Paint.text : .muted)
                .frame(width: Fixed.tab, height: Space.tap)
                .background(isChosen ? AnyShapeStyle(Paint.raised) : AnyShapeStyle(.clear), in: .capsule)
                .overlay(alignment: .topLeading) {
                    if isNew { Unread().offset(Fixed.tabDot) }
                }
                .contentShape(.capsule)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: isNew ? "\(name), new messages" : name))
        .accessibilityAddTraits(isChosen ? .isSelected : [])
        .accessibilityShowsLargeContentViewer {
            if tab == .lead, let look = lead.look {
                Text(verbatim: "\(look.center) \(name)")
            } else {
                Label {
                    Text(verbatim: name)
                } icon: {
                    tab.symbol(isChosen: isChosen).image
                }
            }
        }
    }

    /// In the tabs' greys, the lead's spark too, and as large at every text
    /// size.
    @ViewBuilder
    private func mark(_ tab: Tabs, isChosen: Bool) -> some View {
        if tab == .lead, let look = lead.look {
            Text(verbatim: String(look.center))
                .font(Measures.spark(Fixed.tabSpark))
                .fixedSize()
                .offset(y: -Fixed.tabSparkRise)
        } else {
            tab.symbol(isChosen: isChosen).image
                .font(.system(size: Fixed.tabSymbol, weight: .medium))
        }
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
