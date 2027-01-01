import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

// What stands at the foot of a chat and of a bot's page: the prompt
// (docs/spec-ios.md §2). The Mac app has it on every page.

/// What the prompt says while it's empty, and so where it goes.
enum Hint: Hashable {
    /// To the lead, or to the bot you name.
    case lead(String)
    /// The phone's one chat, with the lead named above it.
    case message(String)
    /// The factory has no lead.
    case nameABot
    /// To a project, or to the bot you name.
    case project(String)
    /// To a bot, or on a card it works on or will.
    case bot(String)
    /// To the bot that asks, on its card.
    case about(String, card: Int)
    /// To the lead, about the card whose page it is.
    case aboutThis
    /// To the lead, about the project whose page it is.
    case aboutProject(String)
    /// To a card's bot, once its work is finished.
    case missing
    /// The same, once its work didn't come in, twice in a row.
    case whatToDo
    /// On a card that nothing starts yet.
    case note

    /// None in a factory without bots, as nobody would get what's written. A
    /// lead that's the only bot is no choice.
    init?(_ leader: Leader, bots: [BotInfo]?) {
        if let bots, bots.isEmpty { return nil }
        if let lead = leader.called, bots?.count == 1 {
            self = .bot(lead)
            return
        }
        self = leader.called.map(Hint.lead) ?? .nameABot
    }

    func shown(isLarge: Bool) -> String {
        switch self {
        case .lead(let lead): "Write to \(lead)" + (isLarge ? "" : " · @ another bot")
        case .message(let lead): "Message \(lead) · @ a bot"
        case .nameABot: "Name a bot with @"
        case .project(let project): "Write to \(project)" + (isLarge ? "" : " · @ a bot")
        case .bot(let bot): "Write to \(bot)"
        case .about(let bot, let card): "Write to \(bot)" + (isLarge ? "" : " about #\(card)")
        case .aboutThis: "Write about this"
        case .aboutProject(let project): "Write about \(project)"
        case .missing: "Say what's missing"
        case .whatToDo: "Say what to do"
        case .note: "Leave a note"
        }
    }

    /// As it's drawn: where it wraps, the `@` keeps to the words it belongs
    /// with, and never stands on a line alone.
    func drawn(isLarge: Bool) -> String {
        let shown = shown(isLarge: isLarge)
        guard let at = shown.firstIndex(of: "@") else { return shown }
        let space = "\u{A0}"
        let held = shown[at...].replacing(" ", with: space)
        let before = String(shown[..<at])
        let isLast = shown.index(after: at) == shown.endIndex
        return (isLast && before.hasSuffix(" ") ? before.dropLast() + space : before) + held
    }

    var spoken: String {
        switch self {
        case .lead(let lead): "Write to \(lead), or to another bot with @"
        case .message(let lead): "Message \(lead), or a bot with @"
        case .project(let project): "Write to the project \(project), or to a bot with @"
        case .nameABot, .bot, .about, .aboutThis, .aboutProject, .missing, .whatToDo, .note: shown(isLarge: false)
        }
    }
}

extension View {
    /// Puts the dock at the foot of what scrolls. Without a hint there's no
    /// prompt. `head` is how much of it, from the top bar
    /// down, the reach line takes.
    /// `isWriting` is set while the prompt stands on the keyboard. `fades` is
    /// off where something of its own stands between the list and the dock.
    func docked(
        _ hint: Hint?, _ writer: Writer? = nil, under head: CGFloat = 0, fades: Bool = true,
        isWriting: Binding<Bool> = .constant(false)
    ) -> some View {
        modifier(
            Docked(hint: hint, writer: writer, head: head, fades: fades, isWriting: isWriting))
    }
}

private struct Docked: ViewModifier {
    let hint: Hint?
    let writer: Writer?
    let head: CGFloat
    let fades: Bool
    @Binding var isWriting: Bool

    /// From the top bar down to the keyboard, or to the screen's safe foot.
    @State private var room = CGFloat.infinity
    @State private var hasSafeFoot = true
    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.isDesk) private var isDesk

    func body(content: Content) -> some View {
        content
            .overlay(alignment: .top) { if isPhone, !isDesk { EdgeShade(edge: .top) } }
            .barred(.bottom) { dock }
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { room = $0 }
            .onGeometryChange(for: Bool.self) { $0.safeAreaInsets.bottom > 0 } action: {
                hasSafeFoot = $0
            }
    }

    @ViewBuilder private var dock: some View {
        if isDesk || whereabouts.answers == nil || writer?.talk == .lead {
            Dock(
                hint: hint, writer: writer, room: room, head: head, fades: fades,
                hasSafeFoot: hasSafeFoot, isRaised: $isWriting)
        }
    }
}

struct Dock: View {
    let hint: Hint?
    /// None before there's a factory to write to.
    let writer: Writer?
    let room: CGFloat
    let head: CGFloat
    let fades: Bool
    let hasSafeFoot: Bool
    /// The screen's own, told whether you write.
    @Binding var isRaisedThere: Bool

    @FocusState private var isWriting: Bool
    /// What the dock is laid out for. It follows `isWriting`, whose own
    /// changes the system never animates.
    @State private var isRaised = false
    /// Whether the way down is over.
    @State private var isAtRest = true
    @State private var height: CGFloat = 0
    /// What the line over the prompt takes, with the space under it.
    @State private var over: CGFloat = 0
    @State private var preview: PostPreview?
    /// What came of the last message that went from here.
    @State private var landed: Landed?
    /// How often one went, and how often one came back.
    @State private var went = 0
    @State private var cameBack = 0
    @State private var recall = Recall()
    @State private var omittedFile: FileContext?
    @State private var answerDraft = UUID()
    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.measures) private var measures
    @Environment(\.isDesk) private var isDesk
    @Environment(\.hasTabs) private var hasTabs
    @Environment(\.isLeadHome) private var isLeadHome
    @Environment(\.tabMarks) private var marks
    @Environment(\.run) private var run
    @Environment(\.questionContext) private var questionContext
    @Environment(\.openReference) private var openReference

    init(
        hint: Hint?, writer: Writer?, room: CGFloat, head: CGFloat, fades: Bool = true,
        hasSafeFoot: Bool, isRaised: Binding<Bool>
    ) {
        (self.hint, self.writer) = (hint, writer)
        (self.room, self.head) = (room, head)
        (self.fades, self.hasSafeFoot) = (fades, hasSafeFoot)
        _isRaisedThere = isRaised
    }

    var body: some View {
        let free = room - head - height
        // Less than a line between the two fades would only be scraps of one.
        let showsList = free - Space.l - Space.xxl >= measures.line
        let tabsRoom = hasTabs && !isRaised && whereabouts.answers == nil ? Space.tap + Space.m : 0
        let questionRoom = max(0, room - Space.xxl - (isDesk ? 0 : head + tabsRoom))
        VStack(spacing: Space.m) {
            if let questionContext {
                // One that arrives waits beside a saved draft too; opened, it may be answered.
                PromptQuestions(context: questionContext, isWriting: isWriting || !draft.isEmpty, room: questionRoom) {
                    if let hint { prompt(hint) }
                }
            } else {
                if let hint { prompt(hint) }
                else if !isDesk, let writer, writer.isPage {
                    ReceiptLine(store: writer.store)
                        .padding(.horizontal, Phone.dockInset)
                }
            }
            // Under the prompt, and gone while you write. The Mac app has
            // its sidebar for them.
            if hasTabs, !isRaised, whereabouts.answers == nil, !isDesk {
                PhoneTabs().transition(.opacity.animation(Motion.fade))
            }
        }
        .padding(.bottom, isDesk ? Space.l : isRaised || !hasSafeFoot ? Space.s : 0)
        .frame(maxWidth: .infinity)
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
        .background {
            // On a phone what scrolls passes under all of it, blurred by the
            // system (`barred`).
            if isDesk {
                BottomEdge(over: !showsList ? max(0, free) : fades ? nil : 0)
            } else if isPhone {
                EdgeShade(edge: .bottom)
            }
        }
        .onChange(of: isWriting) {
            if isWriting { isAtRest = false }
            withAnimation(Motion.keyboard) {
                isRaised = isWriting
            } completion: {
                isAtRest = !isRaised
            }
            isRaisedThere = isWriting
        }
        .onChange(of: draft) {
            recall.edited(draft)
            if !draft.isEmpty { landed = nil }
        }
        .onChange(of: offeredFile) { omittedFile = nil }
        .onChange(of: writer?.talk) { recall = Recall() }
        .onChange(of: writer?.store.id) { recall = Recall() }
        .onChange(of: whereabouts.writesOn, initial: true) {
            if let writer, !writer.isPage, whereabouts.takesWords(for: writer.talk) {
                isWriting = true
            }
        }
        .onDisappear { landed = nil }
        .sensoryFeedback(.impact(weight: .light), trigger: went)
        .sensoryFeedback(.error, trigger: cameBack)
    }

    private func prompt(_ hint: Hint) -> some View {
        let text = Binding(get: { draft }, set: { draft = $0 })
        return VStack(spacing: 0) {
            // Always there, so that its height is known to be none, too.
            VStack(spacing: 0) {
                // What became of the last one from here, until you write again.
                if let writer, writer.isPage, draft.isEmpty {
                    ReceiptLine(store: writer.store, joined: true)
                        .padding(.horizontal, Corner.field)
                }
                WorkProblemLine()
                WorkPauseLine()
                if let writer = writing {
                    if let file = writer.file {
                        FileContextLine(file: file) { omittedFile = file }
                    }
                    Over(writer: writer, text: text, preview: preview, landed: landed) {
                        landed = nil
                    } send: {
                        send()
                    } recall: { older in
                        guard isDesk, isWriting, let chat,
                            let text = recall.move(older: older, draft: draft, messages: chat.messages.filter { ModelReceipt($0) == nil })
                        else { return false }
                        draft = text
                        return true
                    }
                }
            }
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { over = $0 }
            Prompt(
                // What stands under a phone's bar stays: a chat's name does.
                hint: hint, text: text, room: room - over - (isDesk ? 0 : head), isRaised: isRaised,
                isAtRest: isAtRest, isWriting: $isWriting,
                send: writer?.talk.place == nil ? nil : { send() }
            )
            .modifier(Previewed(writer: writing, text: draft, preview: $preview))
        }
        .padding(.horizontal, isDesk ? Space.l : Phone.dockInset)
        // A saved draft isn't writing. When a question replaces the prompt,
        // it also releases the keyboard's answer lock without losing the draft.
        .onChange(of: isWriting, initial: true) { _, writing in
            writer?.store.answerInteraction.writingPrompt(writing, in: answerDraft)
        }
        .onDisappear {
            writer?.store.answerInteraction.writingPrompt(false, in: answerDraft)
        }
    }

    /// A chat's own, or the one that follows you between the pages.
    private var draft: String {
        get {
            if let chat { return chat.draft }
            guard let factory = writer?.store.id else { return whereabouts.draft }
            return own.map { whereabouts[draftFor: $0, in: factory] } ?? whereabouts[draftIn: factory]
        }
        nonmutating set {
            guard let factory = writer?.store.id else { return whereabouts.draft = newValue }
            if let chat { chat.draft = newValue }
            else if let own { whereabouts[draftFor: own, in: factory] = newValue }
            else { whereabouts[draftIn: factory] = newValue }
        }
    }

    /// The page that keeps its own words.
    private var own: Writer.Target? {
        switch writer?.target {
        case .about?, .bot?: writer?.target
        default: nil
        }
    }

    private var chat: ChatStore? {
        writer.flatMap { $0.isPage ? nil : $0.store.chat($0.talk) }
    }

    private var offeredFile: FileContext? {
        #if os(macOS)
            if isDesk, writer?.store.isHere == true, writer?.talk == .lead, writer?.isPage == false {
                return whereabouts.deskFile
            }
        #endif
        return writer?.file
    }

    /// Preview and send use the very same context. A phone never adds it.
    private var writing: Writer? {
        guard var writer else { return nil }
        writer.file = offeredFile
        if !isDesk || !writer.store.isHere || writer.file == omittedFile { writer.file = nil }
        return writer
    }

    private func send() {
        guard let writer = writing else { return }
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        if isDesk, let reference = Reference.read(
            text, projects: (writer.store.projects.value ?? []).map(\.name), cards: writer.store.referenceCards)
        {
            openReference.does(reference)
            draft = ""
            recall = Recall()
            return
        }
        if isDesk, let called = Called.read(
            text, bots: (writer.store.bots.value ?? []).map(\.id),
            projects: (writer.store.projects.value ?? []).map(\.name))
        {
            switch called {
            case .success(let called):
                if let why = run.does(called, writer.store) {
                    landed = Landed(refused: why)
                } else {
                    draft = ""
                }
            case .failure(let refusal): landed = Landed(refused: refusal.said)
            }
            return
        }
        draft = ""
        let outgoing = writer.whole(text)
        let ticket = whereabouts.beginsSending(in: writer.store)
        // The chat you're in shows it: you may go on writing.
        if writer.isPage { isWriting = false }
        went += 1
        Task {
            let sent = await writer.store.send(
                outgoing, to: writer.talk, fromPage: writer.isPage)
            if case .refused = sent {
                cameBack += 1
                if writer.isPage, draft.isEmpty { draft = text }
            } else {
                omittedFile = nil
            }
            whereabouts.sent(sent, in: writer.store, ticket: ticket)
            landed = Landed(sent, of: writer)
        }
    }
}

extension EnvironmentValues {
    /// Does a command of the Mac app, or says why it can't.
    @Entry var run = Handed<@MainActor (Called, FactoryStore) -> String?> { _, _ in nil }
    @Entry var openReference = Handed<@MainActor (Reference) -> Void> { _ in }
}

// MARK: The prompt

/// Takes text, typed or said, and sends it.
struct Prompt: View {
    let hint: Hint
    @Binding var text: String
    let room: CGFloat
    /// Whether it stands over the keyboard, at its full height.
    let isRaised: Bool
    let isAtRest: Bool
    var isWriting: FocusState<Bool>.Binding
    /// None where nobody would get it.
    let send: (() -> Void)?

    @State private var talk = Talking()
    @Environment(\.isDesk) private var isDesk
    @Environment(\.ears) private var ears
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var size

    /// Around the buttons: a prompt of one line is `Fixed.prompt` high.
    private static let inset = (Fixed.prompt - Space.tap) / 2
    private static let mostLines = 6
    /// The most it shows at the accessibility sizes while you aren't writing,
    /// so that the list stays in reach.
    private static let restingLines = 2

    var body: some View {
        let isLarge = size.isAccessibilitySize
        let isEmpty = text.isEmpty
        // The Mac keeps its existing large-text arrangement; the phone's
        // discs stay beside the words, as in the 402-point drawing.
        let isStacked = isDesk && isLarge && !isEmpty
        let isResting = isLarge && !isEmpty && !isRaised
        let grownLines = Self.lines(in: room, measures, isStacked: isStacked)
        let lines = isResting ? min(Self.restingLines, grownLines) : grownLines
        let layout = isDesk
            ? AnyLayout(PromptLayout(isStacked: isStacked, isCentered: isLarge))
            : AnyLayout(PhonePromptLayout())
        layout {
            leading
            ZStack(alignment: .topLeading) {
                if isEmpty {
                    Text(verbatim: talk.isOn ? "Listening…" : hint.drawn(isLarge: isLarge))
                        .type(.body)
                        .foregroundStyle(Paint.muted)
                        // Never cut: the prompt grows with it.
                        .fixedSize(horizontal: false, vertical: true)
                        // The lead's name takes its place at once.
                        .animation(nil, value: hint)
                        .accessibilityHidden(true)
                }
                // On the way down the field keeps its old limit, and
                // `AtMost` does the moving.
                DraftField(
                    text: $text, hint: hint, lines: isAtRest ? lines : grownLines,
                    isWriting: isWriting)
                    .modifier(AtMost(height: CGFloat(lines) * (measures.line + 1)))
                    .animation(Motion.keyboard, value: lines)
                    .overlay {
                        if isResting {
                            Resting(draft: text, lines: lines)
                                .transition(.opacity.animation(Motion.fade))
                        }
                    }
            }
            .padding(.vertical, Fixed.promptWords)
            Disc(symbol: .send, spoken: "Send", act: canSend ? send : nil)
        }
        .padding(isDesk ? Self.inset : (Phone.promptHeight - Space.tap) / 2)
        // Behind the words and the buttons, so a drag that starts on one of
        // them is theirs.
        .modifier(PromptGround())
        .gesture(dragDown)
        .contentShape(.rect(cornerRadius: Corner.field, style: .circular))
        .onTapGesture { isWriting.wrappedValue = true }
        // A Mac's Return sends, and with Option it's a new line.
        .onSubmit { if canSend { send?() } }
    }

    /// The Mac app has it always and says why it can't hear you. On a phone
    /// that doesn't know your language there's none.
    @ViewBuilder private var leading: some View {
        if let ears = ears ?? (isDesk ? .here : nil) {
            HoldToTalk(text: $text, talk: talk, ears: ears)
        }
    }

    private var canSend: Bool {
        !text.allSatisfy(\.isWhitespace) && text.unicodeScalars.count <= Starts.most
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

/// The ground of the prompt, and of every other field in the Mac app: the
/// system's glass, so that what's written passes under it. On a phone some of
/// the canvas is in it, so that what you write reads over a chat's messages.
/// The tests' pictures have none, as it's drawn by the screen.
struct PromptGround: ViewModifier {
    var corner = Corner.field

    @Environment(\.isDesk) private var isDesk
    @Environment(\.colorScheme) private var scheme

    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: corner, style: .circular)
        if isPhone, !isDesk {
            content
                .glassEffect(
                    .regular.tint(Paint.canvas.color(scheme).opacity(Phone.promptTint)).interactive(),
                    in: shape)
                .overlay { shape.strokeBorder(Paint.fieldEdge, lineWidth: Space.hair) }
        } else if isDesk {
            content
                .glassEffect(.regular.interactive(), in: shape)
                .overlay { shape.strokeBorder(Paint.fieldEdge, lineWidth: Space.hair) }
        } else {
            content
                .background(Paint.field, in: shape)
                .overlay { shape.strokeBorder(Paint.fieldEdge, lineWidth: Space.hair) }
        }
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

/// A round button of the prompt. One that's off is muted on its disc, not
/// dimmed.
struct Disc: View {
    let symbol: Symbol
    let spoken: LocalizedStringKey
    var act: (() -> Void)?

    private var ink: Paint { act == nil ? .muted : .onAccent }

    var body: some View {
        Button {
            act?()
        } label: {
            symbol.drawn(Fixed.discSymbol)
                .foregroundStyle(ink)
                .frame(width: Fixed.disc, height: Fixed.disc)
                .background(act == nil ? Paint.raised : .accentFill, in: .circle)
                .lighterWhenOver(ink)
                .frame(width: Space.tap, height: Space.tap)
        }
        .buttonStyle(AsDrawn())
        .disabled(act == nil)
        .accessibilityLabel(Text(spoken))
    }
}

/// The system's own styles dim a button that's off.
struct AsDrawn: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.environment(\.isPressed, configuration.isPressed)
    }
}

/// One that's off is faint, and as faint as any other.
struct FaintWhenOff: ButtonStyle {
    /// Whether it's off because it does what you asked.
    var isGoing = false

    @Environment(\.isEnabled) private var isEnabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .environment(\.isPressed, configuration.isPressed)
            .opacity(isEnabled || isGoing ? 1 : Fixed.off)
    }
}

/// The Mac's button to talk, words and Send. One layout keeps the field's
/// identity when its large-text arrangement changes; moving between stacks
/// would otherwise lose the keyboard.
private struct PromptLayout: Layout {
    let isStacked: Bool
    /// Whether the buttons stand beside the middle of the words and not
    /// beside their last line.
    let isCentered: Bool
    /// What stands before the words, beside them.
    private func lead(_ parts: Subviews) -> CGFloat {
        isStacked ? 0 : parts.count > 2 ? Space.tap : Space.s
    }

    private func words(_ width: CGFloat, _ parts: Subviews) -> CGSize {
        let beside = isStacked ? 0 : lead(parts) + Space.tap
        let wide = max(0, width - beside - 2 * Space.s)
        let words = parts[parts.count - 2]
        let high = words.sizeThatFits(ProposedViewSize(width: wide, height: nil)).height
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
        let start = bounds.minX + Space.s + lead(subviews)
        subviews[subviews.count - 2].place(
            at: CGPoint(x: start, y: bounds.minY), proposal: ProposedViewSize(size))
        let isBeside = isCentered && !isStacked
        let top = isBeside ? bounds.midY - Space.tap / 2 : bounds.maxY - Space.tap
        if subviews.count > 2 {
            subviews[0].place(at: CGPoint(x: bounds.minX, y: top), proposal: .unspecified)
        }
        subviews[subviews.count - 1].place(
            at: CGPoint(x: bounds.maxX - Space.tap, y: top), proposal: .unspecified)
    }
}
