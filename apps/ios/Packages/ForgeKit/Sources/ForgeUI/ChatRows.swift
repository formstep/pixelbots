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

/// Your words, as you wrote them: nothing in them is read but the bots you
/// name.
struct Bubble: View {
    let text: String
    let bots: Set<String>
    /// When it was written. None before the Mac has it.
    var time: String?
    /// How wide the screen's text is.
    let wide: CGFloat

    @Environment(\.measures) private var measures

    var body: some View {
        Narrowed(width: wide * Fixed.bubbleShare) {
            Text(words)
                .reads()
                .foregroundStyle(Paint.text)
                .padding(.vertical, Fixed.bubbleWords)
                .padding(.horizontal, Space.l)
                .background(Paint.panel, in: .rect(cornerRadius: Corner.bubble))
                .lifts(as: .rect(cornerRadius: Corner.bubble))
                .contextMenu {
                    CopyButton(words: text)
                    if let time { Section(time) {} }
                }
        }
        .frame(maxWidth: .infinity, alignment: .trailing)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(
            Text(verbatim: ["You", time, marked(text, .many)].compactMap(\.self).joined(separator: ", ")))
    }

    private var words: AttributedString {
        let shown = held(marked(text, .many))
        var words = AttributedString(shown)
        words.font = measures.font(.body)
        for found in shown.matches(of: /(?:^|[\s(])(@([\w-]+))/) where bots.contains(String(found.2)) {
            guard let from = AttributedString.Index(found.1.startIndex, within: words),
                let to = AttributedString.Index(found.1.endIndex, within: words)
            else { continue }
            words[from..<to].font = measures.font(.headline)
        }
        return words
    }
}

/// A message of yours that isn't the Mac's yet, and how it's doing.
struct OutgoingView: View {
    let message: Outgoing
    let bots: Set<String>
    let wide: CGFloat
    /// With the Mac away nothing can be sent.
    let isConnected: Bool
    let send: () -> Void
    let delete: () -> Void

    @Environment(\.measures) private var measures

    var body: some View {
        VStack(alignment: .trailing, spacing: Space.s) {
            Bubble(text: message.text, bots: bots, wide: wide)
            switch message.state {
            case .going: EmptyView()
            case .held: under("Not sent yet", sends: "Send", canDelete: isConnected)
            case .unconfirmed: under("Not confirmed", sends: "Send again", canDelete: true)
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
                Symbol.failed.image
                    .font(Symbol.failed.font(beside: .footnote, measures))
                    .accessibilityHidden(true)
            }
            Text(verbatim: words)
                .type(.footnote)
                .multilineTextAlignment(isBad ? .leading : .trailing)
        }
        .foregroundStyle(isBad ? Paint.bad : .muted)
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
        if isConnected { TextButton(words: sends, act: send) }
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
    }
}

/// Who wrote what stands under it, and when.
struct Who: View {
    let name: String
    let look: Look?
    let time: String?
    /// Over a reply being written its spark turns.
    var isWriting = false

    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        let spark = Spark(look: look)
        HStack(alignment: .firstTextBaseline, spacing: Space.s) {
            InlineSpark(look: look, face: .subheadline, works: isWriting)
            let side = size.isAccessibilitySize
                ? AnyLayout(VStackLayout(alignment: .leading, spacing: 0))
                : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: Space.s))
            side {
                Text(verbatim: name)
                    .type(.subheadlineSemibold)
                    .foregroundStyle(spark.paint)
                if let time {
                    Text(verbatim: time)
                        .type(.subheadline)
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
                    symbol.image
                        .font(symbol.font(beside: .subheadline, measures))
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
                    Symbol.failed.image
                        .font(Symbol.failed.font(beside: .subheadline, measures))
                        .foregroundStyle(Paint.bad)
                } else {
                    Text(verbatim: " ")
                }
            }
            .frame(width: measures.lead, alignment: .leading)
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
private func unbroken(_ code: String) -> String {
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
            .type(.footnote)
            .foregroundStyle(Paint.muted)
            .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var line: Text {
        let words = Text(verbatim: held(words))
        guard let standing else { return words }
        return Text("\(Text.status(standing, measures, in: .footnote)) · \(words)")
    }
}

/// Something that waits for you, where it arose. It opens the ask with
/// milestone I3.
struct AskNotice: View {
    let what: String

    @Environment(\.measures) private var measures

    var body: some View {
        HStack(spacing: Space.m) {
            Symbol.asks.image
                .font(Symbol.asks.font(beside: .body, measures))
                .foregroundStyle(Paint.accentFill)
                .accessibilityHidden(true)
            words
                .type(.body)
                .foregroundStyle(Paint.text)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.vertical, Space.m)
        .padding(.horizontal, Space.l)
        .frame(minHeight: Space.control)
        .background(Paint.panel, in: .rect(cornerRadius: Corner.box))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: what.replacing("`", with: "")))
    }

    /// forged writes a command, a path and a tool between backticks, and
    /// spells one that's in them out.
    private var words: Text {
        let parts = what.split(separator: "`", omittingEmptySubsequences: false)
        guard parts.count.isMultiple(of: 2) == false else { return Text(verbatim: held(what)) }
        return parts.enumerated().reduce(Text(verbatim: "")) { line, part in
            let (at, words) = (part.offset, String(part.element))
            let isCode = !at.isMultiple(of: 2)
            let said = isCode
                ? Text(verbatim: unbroken(words)).font(
                    measures.mono(.body, share: Fixed.codeShare))
                : Text(verbatim: held(words))
            return Text("\(line)\(said)")
        }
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
    let stop: () async -> Void

    @State private var asks = false
    @State private var stopped = 0
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        let isLarge = size.isAccessibilitySize
        // Alone, Stop keeps to its edge at every size.
        let side = isLarge && standing != nil
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 0))
            : AnyLayout(HStackLayout(spacing: Space.m))
        side {
            words
                .type(.subheadline)
                .foregroundStyle(Paint.muted)
                .frame(maxWidth: .infinity, alignment: .leading)
                .accessibilityLabel(Text(verbatim: spoken))
            Button {
                asks = true
            } label: {
                HStack(spacing: Fixed.markRoom) {
                    Symbol.stopped.image
                        .font(Symbol.stopped.font(beside: .subheadline, measures))
                        .foregroundStyle(canStop ? Paint.bad : .muted)
                    Text("Stop")
                        .type(.subheadlineSemibold)
                        .foregroundStyle(canStop ? Paint.text : .muted)
                }
                .frame(minWidth: Space.tap, minHeight: Space.tap)
                .contentShape(.rect)
            }
            .buttonStyle(AsDrawn())
            .disabled(!canStop)
            .accessibilityLabel(Text(verbatim: "Stop \(bot)'s run"))
            .confirmationDialog(
                Text(verbatim: "Stop \(bot)'s run?"), isPresented: $asks, titleVisibility: .visible
            ) {
                Button("Stop run", role: .destructive) {
                    stopped += 1
                    Task { await stop() }
                }
                Button("Keep going", role: .cancel) {}
            }
            .sensoryFeedback(.impact(weight: .medium), trigger: stopped)
        }
        .padding(.top, -Space.s)
        .padding(.bottom, isLarge ? 0 : -Space.s)
    }

    private var words: Text {
        guard let standing else { return Text(verbatim: "") }
        let status = Text.status(standing, measures)
        let line = time.map { Text("\(status) · \(Text(verbatim: $0))") } ?? status
        guard isNamed else { return line }
        let spark = Text.spark(look, measures, in: .subheadline)
        let name = Text(verbatim: bot)
            .font(measures.font(.subheadlineSemibold))
            .foregroundStyle(Spark(look: look).paint)
        return Text("\(spark)\u{A0}\(name) · \(line)")
    }

    private var spoken: String {
        [isNamed ? bot : nil, standing?.word, time.map(aloud(lasted:))]
            .compactMap(\.self).joined(separator: ", ")
    }
}

/// Everything that waits for you, at the end of the lead's chat, in one row.
/// The asks themselves come into it with milestone I3 (card #139): until
/// then it opens nothing.
struct WaitingRow: View {
    let count: Int

    @Environment(\.measures) private var measures

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.m) {
            Symbol.asks.image
                .font(Symbol.asks.font(beside: .body, measures))
                .foregroundStyle(Paint.accentFill)
            Text(verbatim: "\(count) waiting")
                .type(.body)
                .foregroundStyle(Paint.text)
        }
        .padding(.vertical, Space.m)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: waitForYou(count)))
    }
}
