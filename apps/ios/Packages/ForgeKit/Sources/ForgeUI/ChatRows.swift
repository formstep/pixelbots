import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

// What a chat is made of (apps/ios/DESIGN.md, Chat).

/// Over the messages of a day.
struct DayLine: View {
    let day: String

    var body: some View {
        Text(verbatim: day)
            .type(.footnote)
            .foregroundStyle(Paint.muted)
            .frame(maxWidth: .infinity)
            .accessibilityAddTraits(.isHeader)
    }
}

/// Your words, read as a bot's are, with the bots you name standing out. The
/// Mac has them as you wrote them, and so has Copy.
struct Bubble: View {
    let reading: Reading
    /// Which of its parts are in it. With the piece before it right over it,
    /// it's as if they were one bubble.
    let parts: Range<Int>
    let bots: Set<String>
    /// When it was written. None before the Mac has it.
    var time: String?
    var revise: (() -> Void)?
    /// Opens the whole of one that's cut.
    let showAll: () -> Void

    @Environment(\.measures) private var measures
    @Environment(\.colorScheme) private var scheme
    @Environment(\.messageNames) private var names

    var body: some View {
        // Code and tables need the room.
        let isWide = reading.parts.contains { if case .line = $0.block { false } else { true } }
        let bubble = bubble(isWide: isWide)
            .frame(maxWidth: .infinity, alignment: .trailing)
        // What can be tapped or scrolled in it is heard on its own.
        if isWide || reading.hasLinks(in: names) || reading.cutFrom != nil {
            bubble
                .accessibilityElement(children: .contain)
                .accessibilityLabel(Text(verbatim: isFirst ? who : ""))
        } else {
            bubble
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(Text(verbatim: isFirst ? "\(who), \(spoken)" : spoken))
        }
    }

    private var isFirst: Bool { parts.lowerBound == 0 }
    private var isLast: Bool { parts.upperBound == reading.parts.count }

    private var shape: UnevenRoundedRectangle {
        let (top, bottom) = (isFirst ? Corner.bubble : 0, isLast ? Corner.bubble : 0)
        return UnevenRoundedRectangle(
            topLeadingRadius: top, bottomLeadingRadius: bottom, bottomTrailingRadius: bottom,
            topTrailingRadius: top)
    }

    private func bubble(isWide: Bool) -> some View {
        Narrowed(share: isWide ? 1 : Fixed.bubbleShare) {
            VStack(alignment: .leading, spacing: 0) {
                MarkdownPiece(
                    reading: reading, parts: parts,
                    style: .yours(naming: bots, hasMenu: true, code: .canvas),
                    // The pieces of a high one are all as wide.
                    isWide: isWide || reading.isHigh
                )
                .equatable()
                if isLast, let count = reading.cutFrom {
                    ShowAllCharacters(count: count, open: showAll)
                }
            }
            // Offered its whole height at once, it would cut the lines
            // that need more than their share of it.
            .fixedSize(horizontal: false, vertical: true)
            .padding(.top, isFirst ? Fixed.bubbleWords : 0)
            .padding(.bottom, isLast ? Fixed.bubbleWords : 0)
            .padding(.horizontal, Space.l)
            // Between two pixels their edges would let the canvas through, so
            // each reaches under the next.
            .background {
                // A bot's words have the panel: yours are a step lighter.
                shape.fill(Paint.raised).padding(.bottom, isLast ? 0 : -Space.hair)
            }
            .lifts(as: shape)
            .contextMenu {
                CopyButton(words: reading.text)
                if let revise { Button("Change instruction", action: revise) }
                if let time { Section(time) {} }
            }
        }
    }

    private var who: String {
        ["You", time].compactMap(\.self).joined(separator: ", ")
    }

    /// Its lines, without their marks.
    private var spoken: String {
        let ink = Ink(markup: reading.markup, cards: [], measures: measures, scheme: scheme)
        return reading.parts[parts].compactMap { part in
            guard case .line(let line) = part.block, line.rule != .across else { return nil }
            let marks = part.own.compactMap(\.spoken).map { $0.hasSuffix(" ") ? $0 : "\($0), " }
            return marks.joined() + ink.spoken(ink.words(of: line))
        }.joined(separator: "\n")
    }
}

extension Reading {
    /// Whether any of its lines has an address in it, which can be opened.
    fileprivate func hasLinks(in names: MessageNames?) -> Bool {
        markup.blocks.contains { block in
            guard case .line(let line) = block else { return false }
            return line.pieces.contains {
                [.link, .picture].contains($0.look.voice) || names?.links(in: markup, piece: $0).isEmpty == false
            }
        }
    }
}

/// A message of yours that isn't the Mac's yet, and how it's doing.
struct OutgoingView: View {
    let message: Outgoing
    /// Its words.
    let reading: Reading
    let bots: Set<String>
    /// With the Mac away nothing can be sent.
    let isConnected: Bool
    /// Then it can only be deleted.
    let isTooOld: Bool
    /// An old destination exposed in the one phone Chat: only explicit retry.
    var isRetained = false
    let showAll: () -> Void
    let send: () -> Void
    let delete: () -> Void

    @Environment(\.measures) private var measures
    @Environment(\.device) private var device

    static let tooOld =
        "Not confirmed, and too old to send again. Look on your Mac whether it arrived."

    var body: some View {
        VStack(alignment: .trailing, spacing: Space.s) {
            Bubble(
                reading: reading, parts: reading.parts.indices, bots: bots, showAll: showAll)
            switch message.state {
            case .going: EmptyView()
            case .held: under("Not sent yet", sends: message.hasBeenAttempted ? "Send again" : "Send", canDelete: isRetained || isConnected)
            case .unconfirmed:
                under(
                    isTooOld ? device.said(Self.tooOld) : "Not confirmed", sends: "Send again",
                    canDelete: true)
            case .refused(let words): under(flowing(words), sends: "Send again", isBad: true, canDelete: true)
            }
        }
    }

    @ViewBuilder
    private func under(
        _ words: String, sends: LocalizedStringKey, isBad: Bool = false, canDelete: Bool
    ) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: Fixed.markRoom) {
            if isBad {
                Symbol.failed.drawn(beside: .footnote, measures)
                    .foregroundStyle(Paint.failed)
                    .accessibilityHidden(true)
            }
            Text(verbatim: words)
                .type(.footnote)
                .multilineTextAlignment(isBad ? .leading : .trailing)
        }
        .foregroundStyle(isBad ? Paint.text : .muted)
        if canDelete {
            // Side by side, or one under the other where that's too wide.
            ViewThatFits(in: .horizontal) {
                HStack(spacing: Space.m) { buttons(sends) }
                VStack(alignment: .trailing, spacing: Space.s) { buttons(sends) }
            }
        }
    }

    @ViewBuilder
    private func buttons(_ sends: LocalizedStringKey) -> some View {
        if isConnected, !isTooOld { TextButton(words: sends, act: send) }
        TextButton(words: "Delete", act: delete)
    }
}

struct TextButton: View {
    let words: LocalizedStringKey
    let act: () -> Void

    var body: some View {
        Button(action: act) {
            Text(words)
                .type(.subheadlineSemibold)
                .foregroundStyle(Paint.text)
                .frame(minWidth: Space.tap, minHeight: Space.tap)
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .hovered(taller: -Space.s)
    }
}

/// Who wrote what stands under it, and when.
struct Who: View {
    let name: String
    let look: Look?
    let time: String?
    /// Whether it's being written now.
    var isWriting = false

    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.s) {
            InlineFace(look: look, face: .subheadline, works: isWriting)
            let side = size.isAccessibilitySize
                ? AnyLayout(VStackLayout(alignment: .leading, spacing: 0))
                : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: Space.s))
            side {
                Text(verbatim: name)
                    .type(.subheadlineSemibold)
                    .foregroundStyle(look.map { Paint($0.hue) } ?? .muted)
                if let time {
                    Text(verbatim: time)
                        .type(.footnote)
                        .fixedSize(horizontal: !size.isAccessibilitySize, vertical: true)
                        .foregroundStyle(Paint.muted)
                }
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }
}

/// What a bot did before it wrote, in a line. A tap shows each step.
struct Fold: View {
    let steps: [Step]
    /// What its run wrote before, once that's folded too.
    var earlier: [MessageInfo] = []
    var stepsOfEarlier: (MessageInfo) -> [Step] = { _ in [] }
    var cards: Set<Int> = []
    let isOpen: Bool
    let toggle: () -> Void

    @Environment(\.measures) private var measures

    var body: some View {
        let words = (earlier.flatMap(stepsOfEarlier) + steps).summed(earlier: earlier.count)
        VStack(alignment: .leading, spacing: 0) {
            Button(action: toggle) {
                HStack(alignment: .firstTextBaseline, spacing: Fixed.markRoom) {
                    let symbol = isOpen ? Symbol.menu : .opens
                    symbol.drawn(beside: .subheadline, measures)
                        .frame(width: Space.m)
                        .accessibilityHidden(true)
                    Text(verbatim: words)
                        .type(.subheadline)
                        .multilineTextAlignment(.leading)
                }
                .foregroundStyle(Paint.muted)
                .padding(.vertical, Space.m)
                .frame(maxWidth: .infinity, minHeight: Space.tap, alignment: .leading)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .hovered()
            .accessibilityValue(isOpen ? "open" : "closed")
            if isOpen {
                VStack(alignment: .leading, spacing: Space.m) {
                    ForEach(earlier) { message in
                        list(stepsOfEarlier(message))
                        MarkdownView(text: message.text, cards: cards).equatable()
                    }
                    list(steps)
                }
                .padding(.bottom, Space.m)
            }
        }
        // It's 44 to tap, in the room of its one line.
        .padding(.vertical, -Space.m)
    }

    @ViewBuilder
    private func list(_ steps: [Step]) -> some View {
        if !steps.isEmpty {
            VStack(alignment: .leading, spacing: Space.xs) {
                ForEach(Array(steps.enumerated()), id: \.offset) { _, step in
                    StepLine(step: step)
                }
            }
        }
    }
}

/// One step. Where it failed, its mark hangs before the verb, so that the
/// verbs line up.
private struct StepLine: View {
    let step: Step

    @Environment(\.measures) private var measures

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 0) {
            Group {
                if step.isFailed {
                    Symbol.failed.drawn(beside: .subheadline, measures)
                        .foregroundStyle(Paint.failed)
                } else {
                    Text(verbatim: " ")
                }
            }
            .frame(width: Space.hang, alignment: .leading)
            let on = Text(verbatim: held(step.on)).font(measures.mono(.subheadline, share: Fixed.stepShare))
            Text("\(Text(verbatim: step.verb)) \(on)")
                .type(.subheadline)
                .foregroundStyle(Paint.muted)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(
            Text(verbatim: "\(step.isFailed ? "failed, " : "")\(step.verb) \(step.on)"))
    }
}

/// `code` whose words aren't broken at their dashes and slashes.
func unbroken(_ code: String) -> String {
    code.split(separator: " ", omittingEmptySubsequences: false)
        .map { $0.map(String.init).joined(separator: "\u{2060}") }
        .joined(separator: " ")
}

/// A line of Forge's own, muted and small.
struct ForgeLine: View {
    var standing: Standing?
    let words: String

    @Environment(\.measures) private var measures

    var body: some View {
        line
            .livingMarks(standing == .working)
            .type(.footnote)
            .foregroundStyle(Paint.muted)
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityLabel(
                Text(verbatim: [standing?.word, words].compactMap(\.self).joined(separator: ", ")))
    }

    private var line: Text {
        let words = coded
        guard let standing else { return words }
        return Text("\(Text.status(standing, measures, in: .footnote)) · \(words)")
    }

    private var coded: Text {
        Self.parts(of: words).enumerated().reduce(Text(verbatim: "")) { line, part in
            let text = Text(verbatim: held(part.element))
            let isCode = !part.offset.isMultiple(of: 2)
            return Text("\(line)\(isCode ? text.font(measures.mono(.footnote)) : text)")
        }
    }

    /// Words, code, words and so on: what stands between two backticks is
    /// code, without them. One that never ends is none.
    nonisolated static func parts(of words: String) -> [String] {
        let parts = words.split(separator: "`", omittingEmptySubsequences: false).map(String.init)
        return parts.count.isMultiple(of: 2) ? [words] : parts
    }
}

/// Something that waits for you, where it arose. It opens the ask with
/// milestone I3.
struct AskNotice: View {
    let what: String
    /// Whether it stands in a card of its own, which has the ground.
    var isBare = false

    @Environment(\.measures) private var measures

    var body: some View {
        if isBare { line } else { boxed }
    }

    private var boxed: some View {
        line
            .padding(.vertical, Space.m)
            .padding(.horizontal, Space.l)
            .frame(minHeight: Space.control)
            .background(Paint.panel, in: .rect(cornerRadius: Corner.box))
    }

    private var line: some View {
        HStack(spacing: Space.m) {
            Symbol.waits.drawn(beside: .body, measures)
                .foregroundStyle(Paint.attention)
                .accessibilityHidden(true)
            Text.coded(what, measures, in: .body)
                .type(.body)
                .foregroundStyle(Paint.text)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: what.spoken))
    }
}

/// What waits for you, in the chat it arose in: whole and with its answers on
/// the Mac, a card that opens its page on the phone.
struct AskInChat: View {
    let id: Int
    let what: String
    let store: FactoryStore
    let seen: Seen

    @Environment(\.isDesk) private var isDesk
    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.run) private var run

    var body: some View {
        if isDesk {
            Button {
                whereabouts.ask = id
                whereabouts.questions(in: store).open(.ask(id))
                _ = run.does(Called(.waiting), store)
            } label: {
                AskNotice(what: what, isBare: true)
                    .padding(.vertical, Space.m)
                    .padding(.horizontal, Space.l)
                    .frame(minHeight: Space.control)
            }
            .buttonStyle(ChatPanelStyle())
        } else {
            card
        }
    }
}

extension AskInChat {
    fileprivate var card: some View {
        AskCard(id: id, what: what, waits: store.asks.value?.contains { $0.id == id } ?? false)
    }
}

extension Text {
    /// Words of Forge's with what a machine reads in them, as a command, a
    /// path or a tool. forged writes it between backticks, and spells one
    /// that's in it out. In `apart`, what's to be typed has a color of its own
    /// and stays in one line.
    static func coded(
        _ words: String, _ measures: Measures, in face: Typeface, apart: Paint? = nil
    ) -> Text {
        let parts = words.split(separator: "`", omittingEmptySubsequences: false)
        guard !parts.count.isMultiple(of: 2) else { return Text(verbatim: held(words)) }
        return parts.enumerated().reduce(Text(verbatim: "")) { line, part in
            let words = String(part.element)
            if part.offset.isMultiple(of: 2) { return Text("\(line)\(Text(verbatim: held(words)))") }
            let font = measures.mono(face, share: Fixed.codeShare)
            guard let apart else { return Text("\(line)\(Text(verbatim: unbroken(words)).font(font))") }
            let whole = Text(verbatim: words.replacing(" ", with: "\u{A0}"))
            return Text("\(line)\(whole.font(font).foregroundStyle(apart))")
        }
    }
}

extension String {
    /// The same, read aloud.
    var spoken: String { replacing("`", with: "") }
}

/// Under how a run stands that can go on, on whatever isn't the Mac that says
/// so: the mark there says you're needed.
struct GoesOnThere: View {
    @Environment(\.device) private var device

    var body: some View {
        Text(verbatim: device.said("Let this run go on from your Mac."))
            .type(.footnote)
            .foregroundStyle(Paint.muted)
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// How a run goes that hasn't ended, and its Stop.
struct LiveLine: View {
    /// None where a notice over it says that it waits for you.
    let standing: Standing?
    let time: String?
    let bot: String
    let look: Look?
    /// Whether no word of its bot's is over it, which would say whose it is.
    let isNamed: Bool
    let canStop: Bool
    /// None unless it stopped on its way and waits for your word to go on.
    let goesOn: GoesOn?
    let stop: () async -> Void

    /// Where you give that word: only on the Mac that runs Forge.
    enum GoesOn {
        case here(() async -> Void)
        case there
    }

    @State private var asks = false
    @State private var stopped = 0
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var size
    @Environment(\.isDesk) private var isDesk

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xs) {
            line
            if case .there = goesOn { GoesOnThere() }
        }
    }

    @ViewBuilder
    private var line: some View {
        let isLarge = size.isAccessibilitySize
        // Alone, Stop keeps to its edge at every size.
        let side = isLarge && standing != nil
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: Space.m))
            : AnyLayout(HStackLayout(spacing: Space.m))
        side {
            // Under its bot's words the face over them moves.
            Living(life: isNamed && standing == .working ? .working : .still, look: look) { moment in
                words(moment)
                    .livingMarks(standing == .working)
                    .type(.subheadline)
                    .foregroundStyle(Paint.muted)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .accessibilityLabel(Text(verbatim: spoken))
            }
            if case .here(let goOn) = goesOn {
                Button("Go on") { Task { await goOn() } }
                    .buttonStyle(AnswerStyle(isFirst: true))
                    .disabled(!canStop)
                    .accessibilityLabel(Text(verbatim: "Let \(bot)'s run go on"))
            }
            button
        }
        .padding(.top, -Space.s)
        .padding(.bottom, isLarge ? 0 : -Space.s)
    }

    private var button: some View {
        Button {
            asks = true
        } label: {
            HStack(spacing: Fixed.markRoom) {
                Symbol.stopped.drawn(beside: .subheadline, measures)
                    .foregroundStyle(canStop ? Paint.bad : .muted)
                Text("Stop")
                    .type(.subheadlineSemibold)
                    .foregroundStyle(canStop ? Paint.text : .muted)
            }
            .frame(minWidth: Space.tap, minHeight: Space.tap)
            .contentShape(.rect)
        }
        .buttonStyle(AsDrawn())
        .hovered(taller: -Space.s)
        .disabled(!canStop)
        // A phone says what a bot does, and not how: it has no runs.
        .accessibilityLabel(Text(verbatim: isDesk ? "Stop \(bot)'s run" : "Stop \(bot)"))
        .confirmationDialog(
            Text(verbatim: isDesk ? "Stop \(bot)'s run?" : "Stop \(bot)?"), isPresented: $asks,
            titleVisibility: .visible
        ) {
            Button(isDesk ? "Stop run" : "Stop", role: .destructive) {
                stopped += 1
                Task { await stop() }
            }
            Button("Keep going", role: .cancel) {}
        }
        .sensoryFeedback(.impact(weight: .medium), trigger: stopped)
    }

    private func words(_ moment: Creature.Moment) -> Text {
        guard let standing else { return Text(verbatim: "") }
        let status = Text.status(standing, measures)
        let line = time.map { Text("\(status) · \(Text(verbatim: $0))") } ?? status
        guard isNamed else { return line }
        let face = Text.face(look, measures, in: .subheadline, does: moment)
        let name = Text(verbatim: bot)
            .font(measures.font(.subheadlineSemibold))
            .foregroundStyle(look.map { Paint($0.hue) } ?? .muted)
        return Text("\(face)\u{A0}\(name) · \(line)")
    }

    private var spoken: String {
        [isNamed ? bot : nil, standing?.word, time.map(aloud(lasted:))]
            .compactMap(\.self).joined(separator: ", ")
    }
}
