import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// An ask whole (docs/spec-ios.md §6): what's asked and where it belongs,
/// everything that isn't Forge's in a box, the Mac's facts, and after all
/// they cover the answers.
struct AskView: View {
    let page: AskPage
    let look: Look?
    /// The chat it arose in, which its head opens.
    let talk: Talk?
    /// Whether an answer can be given now.
    let isOn: Bool
    /// Off for a moment after it came, where asks take each other's place.
    var takesTaps = true
    var isAway = false
    /// What became of your answer to a mention.
    var dismissal: Dismissal?
    /// Whether the answers stand under this, as the Mac app's `DeskAnswers`.
    var hasAnswersUnder = false
    /// Answers a mention.
    var dismiss: (AnswerParams.Answer) -> Void = { _ in }

    @Environment(\.measures) private var measures
    @Environment(\.device) private var device

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            AskHead(page: page, look: look, talk: talk)
            ForEach(page.warnings, id: \.self) { AskWarning(words: $0) }
            if !page.box.isEmpty { AskBox(parts: page.box) }
            if !page.facts.isEmpty { Facts(facts: page.facts) }
            ForEach(page.notes, id: \.self) { words in
                Text.coded(words, measures, in: .subheadline)
                    .type(.subheadline)
                    .foregroundStyle(Paint.text)
                    .accessibilityLabel(Text(verbatim: words.spoken))
            }
            if !hasAnswersUnder {
                // A Mac that's paired with another shows none it can't take.
                if let answers = page.answers, device == .phone || !page.isOff {
                    AskAnswers(
                        answers: answers, isOn: isOn && !page.isOff, going: going, dismiss: dismiss
                    )
                    .allowsHitTesting(takesTaps)
                }
                ForEach(page.underAnswers, id: \.self) { under(device.said($0)) }
                if case .mention = page.answers, going == nil {
                    if isAway {
                        under("Connect to answer.")
                    } else if let why = dismissal?.failure {
                        Refusal(words: flowing(device.said(failure: why)))
                    }
                }
            }
            if case .mention(let chat) = page.answers, let talk {
                OpensChat(name: chat, talk: talk)
            }
            if !hasAnswersUnder, let onMac = page.onMac { OnMacView(onMac: onMac) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// The answer that's on its way.
    private var going: AnswerParams.Answer? {
        guard let dismissal, dismissal.isGoing(isAway: isAway) else { return nil }
        return dismissal.answer
    }

    private func under(_ words: String) -> some View {
        Text(verbatim: words)
            .type(.footnote)
            .foregroundStyle(Paint.muted)
    }
}

/// Who asks and what, and where it belongs. It opens that place.
private struct AskHead: View {
    let page: AskPage
    let look: Look?
    let talk: Talk?

    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var size
    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        if let talk {
            Button {
                whereabouts.open(talk)
            } label: {
                line
            }
            .buttonStyle(.plain)
            .hovered()
            .accessibilityLabel(Text(verbatim: spoken))
            .accessibilityAddTraits(.isHeader)
        } else {
            line
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(Text(verbatim: spoken))
                .accessibilityAddTraits(.isHeader)
        }
    }

    private var line: some View {
        HStack(alignment: .top, spacing: Space.m) {
            if page.bot != nil {
                FaceView(look: look, pixel: Pixel.row).padding(.top, Space.xs)
            } else {
                LeadSymbol(symbol: .asks, paint: .accentFill)
                    .frame(height: measures.line + Space.xs + Fixed.askHead)
            }
            VStack(alignment: .leading, spacing: Space.xs) {
                Text.coded(page.head, measures, in: .headline)
                    .type(.headline)
                    .foregroundStyle(Paint.text)
                if let place = page.place {
                    Text(verbatim: held(place))
                        .type(.subheadline)
                        .foregroundStyle(Paint.muted)
                }
            }
            .frame(maxWidth: .infinity, minHeight: Space.tap, alignment: .topLeading)
            if talk != nil, !size.isAccessibilitySize {
                Symbol.opens.drawn(beside: .body, measures)
                    .foregroundStyle(Paint.muted)
                    .frame(maxHeight: .infinity)
            }
        }
        .fixedSize(horizontal: false, vertical: true)
        .contentShape(.rect)
    }

    private var spoken: String {
        [page.head.spoken, page.place].compactMap(\.self).joined(separator: ", ")
    }
}

private struct AskWarning: View {
    let words: String

    @Environment(\.measures) private var measures

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.s) {
            Symbol.warns.drawn(marking: .subheadline, measures)
                .foregroundStyle(Paint.bad)
                .accessibilityHidden(true)
            Text.coded(words, measures, in: .subheadline)
                .foregroundStyle(Paint.text)
        }
        .type(.subheadline)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: words.spoken))
    }
}

// MARK: The box

private struct AskBox: View {
    let parts: [AskPage.Part]

    @Environment(\.measures) private var measures

    var body: some View {
        VStack(alignment: .leading, spacing: Space.m) {
            ForEach(Array(parts.enumerated()), id: \.offset) { _, part in
                view(part)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.vertical, Space.m)
        .padding(.horizontal, Fixed.boxSides)
        .background(Paint.canvas, in: .rect(cornerRadius: Corner.box))
    }

    @ViewBuilder
    private func view(_ part: AskPage.Part) -> some View {
        switch part {
        case .command(let command): CommandView(command: command)
        case .exact(let words):
            Text(verbatim: unbroken(words))
                .font(measures.mono(.subheadline))
                .type(.subheadline)
                .foregroundStyle(Paint.text)
                .accessibilityLabel(Text(verbatim: words))
        case .title(let title):
            Text(verbatim: title)
                .type(.headline)
                .foregroundStyle(Paint.text)
        case .words(let words):
            Text(verbatim: words)
                .type(.body)
                .foregroundStyle(Paint.text)
        case .change(let lines): ChangeView(lines: lines)
        case .facts(let facts): Facts(facts: facts)
        case .planned(let whose, let title, let text):
            VStack(alignment: .leading, spacing: Space.xs) {
                Text(verbatim: whose).type(.footnote).foregroundStyle(Paint.muted)
                Text(verbatim: title).type(.headline).foregroundStyle(Paint.text)
                if let text { Text(verbatim: text).type(.body).foregroundStyle(Paint.text) }
            }
            .padding(.top, Space.xs)
        }
    }
}

/// The command letter for letter. What's hidden in it is a mark in another
/// color, so that it can't pass for a space.
struct CommandView: View {
    let command: String

    @Environment(\.measures) private var measures

    var body: some View {
        let hang = measures.callout.size * Fixed.codeHang
        words
            .type(.callout)
            .textRenderer(Hanging(by: hang))
            .padding(.trailing, hang)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(verbatim: marked(command, .one)))
    }

    private var words: Text {
        markedApart(command).reduce(Text(verbatim: "")) { line, part in
            let said = Text(verbatim: part.isMark ? part.text : unbroken(part.text))
                .font(measures.mono(.callout))
                .foregroundStyle(part.isMark ? Paint.bad : .text)
            return Text("\(line)\(said)")
        }
    }
}

/// What would change in a file, line by line with its numbers.
private struct ChangeView: View {
    let lines: [DiffLine]

    @Environment(\.measures) private var measures

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                if line.kind == .known(.gap) {
                    Text(verbatim: "⋯ \(line.line) unchanged \(line.line == 1 ? "line" : "lines")")
                        .foregroundStyle(Paint.muted)
                } else {
                    view(line)
                }
            }
        }
        .type(.footnote)
    }

    private func view(_ line: DiffLine) -> some View {
        let (sign, paint, spoken) = drawn(line.kind)
        let em = measures.footnote.size
        let text = marked(line.text, .many)
        return HStack(alignment: .top, spacing: 0) {
            Text(verbatim: "\(line.line)")
                .font(measures.mono(.footnote))
                .foregroundStyle(Paint.muted)
                .frame(minWidth: em * Fixed.changeNumber, alignment: .leading)
            Text(verbatim: "\(sign) \(text)")
                .font(measures.mono(.footnote))
                .foregroundStyle(paint)
                .textRenderer(Hanging(by: em * Fixed.codeHang))
                .padding(.trailing, em * Fixed.codeHang)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: "\(spoken), line \(line.line), \(text)"))
    }

    private func drawn(_ kind: Word<DiffLine.Kind>) -> (String, Paint, String) {
        switch kind {
        case .known(.added): ("+", .good, "added")
        case .known(.removed): ("−", .bad, "removed")
        case .known(.kept), .known(.gap): (" ", .text, "unchanged")
        case .other(let word): ("?", .muted, inALine(word))
        }
    }
}

// MARK: The answers

private struct AskAnswers: View {
    let answers: AskPage.Answers
    let isOn: Bool
    let going: AnswerParams.Answer?
    let dismiss: (AnswerParams.Answer) -> Void

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        VStack(spacing: Space.s) {
            switch answers {
            case .signed(let yes, let no):
                AnswerButton(words: yes, isSigned: true) {}
                AnswerButton(words: no, isSigned: true) {}
            case .choices(let choices):
                ForEach(Array(choices.enumerated()), id: \.offset) { _, choice in
                    Choice(words: choice)
                }
                InWords(isField: choices.isEmpty)
            case .notYet(let card):
                AnswerButton(words: "Not yet") { whereabouts.write(on: .card(card)) }
            case .mention:
                AnswerButton(words: "Seen", isGoing: going == .once) { dismiss(.once) }
                AnswerButton(words: "Dismiss it", isGoing: going == .deny) { dismiss(.deny) }
            }
        }
        .buttonStyle(FaintWhenOff())
        .lighterWhenOver()
        .disabled(!isOn || going != nil)
    }
}

/// One that's signed asks for your face, and says so before you tap.
private struct AnswerButton: View {
    let words: String
    var isSigned = false
    var isGoing = false
    let act: () -> Void

    @Environment(\.measures) private var measures

    var body: some View {
        Button(action: act) {
            HStack(spacing: Space.s) {
                if isGoing {
                    ProgressView()
                } else if isSigned {
                    SystemSymbol.faceId.inButton(measures)
                }
                Text(verbatim: words)
                    .type(.headline)
                    .multilineTextAlignment(.center)
            }
            .foregroundStyle(Paint.text)
            .padding(.vertical, Space.m)
            .padding(.horizontal, Space.xl)
            .frame(maxWidth: .infinity, minHeight: Space.control)
            .background(Paint.raised, in: .rect(cornerRadius: Space.control / 2))
            .contentShape(.rect(cornerRadius: Space.control / 2))
        }
        .buttonStyle(FaintWhenOff(isGoing: isGoing))
        .accessibilityLabel(Text(verbatim: spoken))
    }

    private var spoken: String {
        if isGoing { return "\(words), sending" }
        return isSigned ? "\(words), asks for Face ID" : words
    }
}

private struct Choice: View {
    let words: String

    var body: some View {
        Button {} label: {
            Text(verbatim: words)
                .type(.body)
                .foregroundStyle(Paint.text)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.vertical, Space.m)
                .padding(.horizontal, Space.l)
                .frame(minHeight: Space.control)
                .background(Paint.raised, in: .rect(cornerRadius: Corner.box))
        }
    }
}

/// The way to words of your own. With no choices it's the field at once.
private struct InWords: View {
    let isField: Bool

    var body: some View {
        Button {} label: {
            HStack(spacing: 0) {
                Text("Answer in words")
                    .type(.body)
                    .foregroundStyle(Paint.muted)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.vertical, Space.m)
                if isField { Disc(symbol: .send, spoken: "Send").accessibilityHidden(true) }
            }
            .padding(.leading, Space.l)
            .padding(.trailing, isField ? 0 : Space.l)
            .frame(minHeight: Space.control)
            .overlay {
                RoundedRectangle(cornerRadius: Corner.box)
                    .strokeBorder(Paint.edge, lineWidth: Space.hair)
            }
        }
    }
}

/// The chat somebody mentioned you in.
private struct OpensChat: View {
    let name: String
    let talk: Talk

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        let words = talk == .lead ? "Open \(name)" : "Open \(name)'s chat"
        Button {
            whereabouts.open(talk)
        } label: {
            Row(hasLead: false) {
            } main: {
                RowText(title: Text(verbatim: words))
            } tail: {
                Opens()
            }
        }
        .buttonStyle(.plain)
        .hovered()
        .accessibilityLabel(Text(verbatim: words))
    }
}

/// What's answered on the Mac only, and why.
private struct OnMacView: View {
    let onMac: AskPage.OnMac

    @Environment(\.measures) private var measures
    @Environment(\.device) private var device

    var body: some View {
        HStack(alignment: .top, spacing: Space.m) {
            Symbol.onMac.drawn(beside: .subheadline, measures)
                .foregroundStyle(Paint.text)
                .frame(height: measures.subheadline.line)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 0) {
                Text(verbatim: device.said(onMac.head))
                    .type(.subheadlineSemibold)
                    .foregroundStyle(Paint.text)
                if let why = onMac.why {
                    Text(verbatim: device.said(why))
                        .type(.subheadline)
                        .foregroundStyle(Paint.muted)
                }
            }
        }
        .accessibilityElement(children: .combine)
    }
}
