import ForgeWire
import SwiftUI

// What stands at the foot of every screen: the prompt, and under it the
// three tabs. The tabs are the app's own (docs/spec-ios.md §2), so what
// Apple's bar gives is given here.

/// What the prompt says while it's empty, and so where it goes.
enum Hint: Hashable {
    /// To lead, or to the bot you name.
    case askLead
    /// The factory has no lead.
    case nameABot

    /// None in a factory without bots, as nobody would get what's written.
    /// Until the bots are read lead is taken to be there.
    init?(bots: [BotInfo]?) {
        guard let bots else {
            self = .askLead
            return
        }
        guard !bots.isEmpty else { return nil }
        self = bots.contains { $0.id == "lead" } ? .askLead : .nameABot
    }

    func shown(isLarge: Bool) -> String {
        switch self {
        case .askLead: isLarge ? "Ask lead" : "Ask lead · @ another bot"
        case .nameABot: "Name a bot with @"
        }
    }

    var spoken: String {
        switch self {
        case .askLead: "Ask lead, or another bot with @"
        case .nameABot: "Name a bot with @"
        }
    }
}

extension View {
    /// Puts the dock at the foot of what scrolls. Without a hint there's no
    /// prompt, only the tabs. `head` is how much of it, from the top bar
    /// down, the reach line takes.
    func docked(_ hint: Hint?, under head: CGFloat = 0) -> some View {
        modifier(Docked(hint: hint, head: head))
    }
}

private struct Docked: ViewModifier {
    let hint: Hint?
    let head: CGFloat

    /// From the top bar down to the keyboard, or to the screen's safe foot.
    @State private var room = CGFloat.infinity
    @State private var hasSafeFoot = true

    func body(content: Content) -> some View {
        content
            .safeAreaInset(edge: .bottom, spacing: 0) {
                Dock(hint: hint, room: room, head: head, hasSafeFoot: hasSafeFoot)
            }
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { room = $0 }
            .onGeometryChange(for: Bool.self) { $0.safeAreaInsets.bottom > 0 } action: {
                hasSafeFoot = $0
            }
    }
}

struct Dock: View {
    let hint: Hint?
    let room: CGFloat
    let head: CGFloat
    let hasSafeFoot: Bool

    @FocusState private var isWriting: Bool
    @State private var height: CGFloat = 0
    @Environment(\.measures) private var measures

    var body: some View {
        let free = room - head - height
        // Less than a line between the two fades would only be scraps of one.
        let showsList = free - Space.l - Space.xxl >= measures.line
        VStack(spacing: Space.m) {
            if let hint {
                Prompt(hint: hint, room: room, isWriting: $isWriting)
                    .padding(.horizontal, Space.l)
            }
            if !isWriting {
                TabRow().transition(.opacity)
            }
        }
        .padding(.bottom, isWriting || !hasSafeFoot ? Space.s : 0)
        .frame(maxWidth: .infinity)
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
        .background { BottomEdge(over: showsList ? nil : max(0, free)) }
        .animation(Motion.fade, value: isWriting)
    }
}

// MARK: The tabs

private struct TabRow: View {
    @Environment(Whereabouts.self) private var whereabouts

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
        Button {
            whereabouts.tap(tab)
        } label: {
            tab.symbol(isChosen: isChosen).image
                .font(.system(size: Fixed.tabSymbol, weight: .medium))
                .foregroundStyle(isChosen ? Paint.text : .muted)
                .frame(width: Fixed.tab, height: Space.tap)
                .background(isChosen ? AnyShapeStyle(Paint.raised) : AnyShapeStyle(.clear), in: .capsule)
                .contentShape(.capsule)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: tab.rawValue))
        .accessibilityAddTraits(isChosen ? .isSelected : [])
        .accessibilityShowsLargeContentViewer {
            Label {
                Text(verbatim: tab.rawValue)
            } icon: {
                tab.symbol(isChosen: isChosen).image
            }
        }
    }
}

// MARK: The prompt

/// Takes text. Sending it, and the pictures behind the plus, come with the
/// chat (milestone I2): until then both buttons are off.
struct Prompt: View {
    let hint: Hint
    let room: CGFloat
    var isWriting: FocusState<Bool>.Binding

    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var size

    /// Around the buttons: a prompt of one line is `Fixed.prompt` high.
    private static let inset = (Fixed.prompt - Space.tap) / 2
    private static let mostLines = 6

    var body: some View {
        @Bindable var whereabouts = whereabouts
        let isLarge = size.isAccessibilitySize
        let isEmpty = whereabouts.draft.isEmpty
        let isStacked = isLarge && !isEmpty
        PromptLayout(isStacked: isStacked, isCentered: isLarge) {
            Disc(symbol: .add, spoken: "Add a picture")
            ZStack(alignment: .topLeading) {
                if isEmpty {
                    Text(verbatim: hint.shown(isLarge: isLarge))
                        .type(.body)
                        .foregroundStyle(Paint.muted)
                        .accessibilityHidden(true)
                }
                TextField("", text: $whereabouts.draft, axis: .vertical)
                    .textFieldStyle(.plain)
                    .type(.body)
                    .foregroundStyle(Paint.text)
                    .lineLimit(1...Self.lines(in: room, measures, isStacked: isStacked))
                    .focused(isWriting)
                    // Empty, it's one line. The system's field has been seen
                    // to give the height of one drawn before it, at another
                    // text size.
                    .frame(height: isEmpty ? measures.line : nil, alignment: .top)
                    .accessibilityLabel(Text(verbatim: hint.spoken))
            }
            .padding(.vertical, Fixed.promptWords)
            Disc(symbol: .send, spoken: "Send")
        }
        .padding(Self.inset)
        // Behind the words and the buttons, so a drag that starts on one of
        // them is theirs.
        .background {
            RoundedRectangle(cornerRadius: Corner.field, style: .circular)
                .fill(Paint.field)
                .gesture(dragDown)
        }
        .overlay {
            RoundedRectangle(cornerRadius: Corner.field, style: .circular)
                .strokeBorder(Paint.fieldEdge, lineWidth: Space.hair)
        }
        .contentShape(.rect(cornerRadius: Corner.field, style: .circular))
        .onTapGesture { isWriting.wrappedValue = true }
    }

    /// Closes the keyboard, as dragging the list does. A full prompt leaves
    /// too little of the list to drag.
    private var dragDown: some Gesture {
        DragGesture().onChanged { drag in
            if Self.closesKeyboard(drag.translation) { isWriting.wrappedValue = false }
        }
    }

    /// Down, and more down than sideways.
    static func closesKeyboard(_ way: CGSize) -> Bool {
        way.height > abs(way.width)
    }

    /// The most lines it grows to before it scrolls inside: six, or as many
    /// as keep its top `space-s` under the top bar.
    static func lines(in room: CGFloat, _ measures: Measures, isStacked: Bool) -> Int {
        guard room.isFinite else { return mostLines }
        let around = 2 * (Space.s + inset + Fixed.promptWords) + (isStacked ? Space.tap : 0)
        return min(mostLines, max(1, Int((room - around) / measures.line)))
    }
}

/// A round button of the prompt that's off: muted on its disc, not dimmed.
private struct Disc: View {
    let symbol: Symbol
    let spoken: LocalizedStringKey

    var body: some View {
        Button {
        } label: {
            symbol.image
                .font(.system(size: Fixed.discSymbol, weight: .semibold))
                .foregroundStyle(Paint.muted)
                .frame(width: Fixed.disc, height: Fixed.disc)
                .background(Paint.raised, in: .circle)
                .frame(width: Space.tap, height: Space.tap)
        }
        .buttonStyle(AsDrawn())
        .disabled(true)
        .accessibilityLabel(Text(spoken))
    }
}

/// The system's own styles dim a button that's off.
private struct AsDrawn: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
    }
}

/// The plus, the words, the send button. Side by side, or at the
/// accessibility sizes, once you write, the words over the two buttons. One
/// layout for both, as the words would lose the keyboard if they were moved
/// from one stack to another.
private struct PromptLayout: Layout {
    let isStacked: Bool
    /// Whether the buttons stand beside the middle of the words and not
    /// beside their last line.
    let isCentered: Bool

    private func words(_ width: CGFloat, _ parts: Subviews) -> CGSize {
        let beside = isStacked ? 0 : 2 * Space.tap
        let wide = max(0, width - beside - 2 * Space.s)
        let high = parts[1].sizeThatFits(ProposedViewSize(width: wide, height: nil)).height
        return CGSize(width: wide, height: high)
    }

    func sizeThatFits(
        proposal: ProposedViewSize, subviews: Subviews, cache: inout ()
    ) -> CGSize {
        let width = proposal.replacingUnspecifiedDimensions().width
        let words = words(width, subviews).height
        return CGSize(width: width, height: isStacked ? words + Space.tap : max(words, Space.tap))
    }

    func placeSubviews(
        in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()
    ) {
        let size = words(bounds.width, subviews)
        let start = bounds.minX + Space.s + (isStacked ? 0 : Space.tap)
        subviews[1].place(at: CGPoint(x: start, y: bounds.minY), proposal: ProposedViewSize(size))
        let isBeside = isCentered && !isStacked
        let top = isBeside ? bounds.midY - Space.tap / 2 : bounds.maxY - Space.tap
        subviews[0].place(at: CGPoint(x: bounds.minX, y: top), proposal: .unspecified)
        subviews[2].place(
            at: CGPoint(x: bounds.maxX - Space.tap, y: top), proposal: .unspecified)
    }
}
