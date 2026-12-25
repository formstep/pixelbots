import ForgeText
import ForgeWire
import SwiftUI

// What stands at the foot of every screen: the prompt, and under it the
// three tabs. The tabs are the app's own (docs/spec-ios.md §2), so what
// Apple's bar gives is given here.

/// What the prompt says while it's empty, and so where it goes.
enum Hint: Hashable {
    /// To the lead, by what it's called, or to the bot you name.
    case ask(String)
    /// The factory has no lead.
    case nameABot

    /// None in a factory without bots, as nobody would get what's written.
    init?(_ leader: Leader, bots: [BotInfo]?) {
        if let bots, bots.isEmpty { return nil }
        self = leader.called.map(Hint.ask) ?? .nameABot
    }

    func shown(isLarge: Bool) -> String {
        switch self {
        case .ask(let lead): isLarge ? "Ask \(lead)" : "Ask \(lead) · @ another bot"
        case .nameABot: "Name a bot with @"
        }
    }

    var spoken: String {
        switch self {
        case .ask(let lead): "Ask \(lead), or another bot with @"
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
    /// What the dock is laid out for. It follows `isWriting`, whose own
    /// changes the system never animates.
    @State private var isRaised = false
    /// Whether the way down is over.
    @State private var isAtRest = true
    @State private var height: CGFloat = 0
    @Environment(\.measures) private var measures

    var body: some View {
        let free = room - head - height
        // Less than a line between the two fades would only be scraps of one.
        let showsList = free - Space.l - Space.xxl >= measures.line
        VStack(spacing: Space.m) {
            if let hint {
                Prompt(
                    hint: hint, room: room, isRaised: isRaised, isAtRest: isAtRest,
                    isWriting: $isWriting
                )
                .padding(.horizontal, Space.l)
            }
            if !isRaised {
                TabRow().transition(.opacity.animation(Motion.fade))
            }
        }
        .padding(.bottom, isRaised || !hasSafeFoot ? Space.s : 0)
        .frame(maxWidth: .infinity)
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
        .background { BottomEdge(over: showsList ? nil : max(0, free)) }
        .onChange(of: isWriting) {
            if isWriting { isAtRest = false }
            withAnimation(Motion.keyboard) {
                isRaised = isWriting
            } completion: {
                isAtRest = !isRaised
            }
        }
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
    /// Whether it stands over the keyboard, at its full height.
    let isRaised: Bool
    let isAtRest: Bool
    var isWriting: FocusState<Bool>.Binding

    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var size

    /// Around the buttons: a prompt of one line is `Fixed.prompt` high.
    private static let inset = (Fixed.prompt - Space.tap) / 2
    private static let mostLines = 6
    /// The most it shows at the accessibility sizes while you aren't writing,
    /// so that the list stays in reach.
    private static let restingLines = 2

    var body: some View {
        @Bindable var whereabouts = whereabouts
        let isLarge = size.isAccessibilitySize
        let isEmpty = whereabouts.draft.isEmpty
        let isStacked = isLarge && !isEmpty
        let isResting = isStacked && !isRaised
        let grownLines = Self.lines(in: room, measures, isStacked: isStacked)
        let lines = isResting ? min(Self.restingLines, grownLines) : grownLines
        PromptLayout(isStacked: isStacked, isCentered: isLarge) {
            Disc(symbol: .add, spoken: "Add a picture")
            ZStack(alignment: .topLeading) {
                if isEmpty {
                    Text(verbatim: hint.shown(isLarge: isLarge))
                        .type(.body)
                        .foregroundStyle(Paint.muted)
                        // Never cut: the prompt grows with it.
                        .fixedSize(horizontal: false, vertical: true)
                        // The lead's name takes its place at once.
                        .animation(nil, value: hint)
                        .accessibilityHidden(true)
                }
                TextField("", text: $whereabouts.draft, axis: .vertical)
                    .textFieldStyle(.plain)
                    .type(.body)
                    .foregroundStyle(Paint.text)
                    // It takes a new limit at once, so on the way down it
                    // keeps the old one, and `AtMost` does the moving.
                    .lineLimit(1...(isAtRest ? lines : grownLines))
                    .focused(isWriting)
                    // Empty, it's one line. The system's field has been seen
                    // to give the height of one drawn before it, at another
                    // text size.
                    .frame(height: isEmpty ? measures.line : nil, alignment: .top)
                    .accessibilityLabel(Text(verbatim: hint.spoken))
                    .modifier(AtMost(height: CGFloat(lines) * (measures.line + 1)))
                    .animation(Motion.keyboard, value: lines)
                    .overlay {
                        if isResting {
                            Resting(draft: whereabouts.draft, lines: lines)
                                .transition(.opacity.animation(Motion.fade))
                        }
                    }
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

/// Cuts what's higher at its foot, and moves when the height changes. The
/// system's line is up to a point higher than `Measures` has it, so a caller
/// gives that much more.
private struct AtMost: ViewModifier {
    let height: CGFloat

    func body(content: Content) -> some View {
        Cut(height: height) { content }.clipped()
    }

    private struct Cut: Layout {
        var height: CGFloat

        var animatableData: CGFloat {
            get { height }
            set { height = newValue }
        }

        func sizeThatFits(
            proposal: ProposedViewSize, subviews: Subviews, cache: inout ()
        ) -> CGSize {
            let whole = subviews[0].sizeThatFits(proposal)
            return CGSize(width: whole.width, height: min(whole.height, height))
        }

        func placeSubviews(
            in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()
        ) {
            let whole = ProposedViewSize(width: bounds.width, height: nil)
            subviews[0].place(at: bounds.origin, proposal: whole)
        }
    }
}

/// The start of a draft, drawn over the field while you aren't writing: the
/// field itself stops wherever it was scrolled to, and has no "…". The field
/// stays under it, with its cursor, and is what VoiceOver reads.
struct Resting: View {
    let draft: String
    let lines: Int

    var body: some View {
        Text(verbatim: draft)
            .type(.body)
            .foregroundStyle(Paint.text)
            .lineLimit(lines)
            .truncationMode(.tail)
            // The field can be a little lower than these lines, and then the
            // last would be left out.
            .fixedSize(horizontal: false, vertical: true)
            // As high as the field all the same, so they hold to its top.
            .frame(maxWidth: .infinity, minHeight: 0, maxHeight: .infinity, alignment: .topLeading)
            .background(Paint.field)
            // A tap here is the prompt's: the field's own would move the
            // cursor.
            .contentShape(.rect)
            .accessibilityHidden(true)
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
