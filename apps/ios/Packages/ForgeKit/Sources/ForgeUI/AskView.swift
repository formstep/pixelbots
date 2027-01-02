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
    var giving = Giving()
    /// Whether the answers stand under this, as the Mac app's `DeskAnswers`.
    var hasAnswersUnder = false

    @Environment(\.promptQuestionQueue) private var questionQueue
    @Environment(\.isDesk) private var isDesk

    @Environment(\.measures) private var measures
    @Environment(\.device) private var device
    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            let head = isDesk ? AnyLayout(QuestionHeadLayout(flexible: 0, spacing: Space.s))
                : AnyLayout(HStackLayout(alignment: .top, spacing: Space.s))
            head {
                AskHead(page: page, look: look, talk: talk)
                if let questionQueue { QuestionControls(queue: questionQueue) }
            }
            ForEach(page.warnings, id: \.self) { AskWarning(words: $0) }
            if !page.box.isEmpty { AskBox(parts: page.box) }
            let facts = page.facts.filter { $0.name != "asked" }
            if !isDesk, hasAnswersUnder, let scope = page.simpleCommandScope {
                Text(verbatim: scope).type(.subheadline).foregroundStyle(Paint.text)
            } else if !facts.isEmpty {
                Facts(facts: facts)
            }
            ForEach(page.notes, id: \.self) { words in
                Text.coded(words, measures, in: .subheadline)
                    .type(.subheadline)
                    .foregroundStyle(Paint.text)
                    .accessibilityLabel(Text(verbatim: words.spoken))
            }
            if !hasAnswersUnder {
                AskReplies(page: page, giving: giving, isOn: isOn, takesTaps: takesTaps, isAway: isAway)
                AskDetails(page: page, talk: talk)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .onChange(of: whereabouts.answers, initial: true) { _, ask in
            giving.interaction?.writingOn = ask
        }
    }

}

/// The same remote answers below an ask or below its scrolling prompt panel.
/// Their eligibility and signing still belong to PhoneAnswers.
struct AskReplies: View {
    let page: AskPage
    let giving: Giving
    let isOn: Bool
    var takesTaps = true
    var isAway = false

    @Environment(\.device) private var device

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            if let answers = page.answers, device == .phone || !page.isOff(giving.way) {
                AskAnswers(
                    answers: answers, giving: giving,
                    isOn: isOn && giving.standing.takesAnswers && !page.isOff(giving.way)
                )
                .allowsHitTesting(takesTaps)
            }
            if !isAway, let problem = giving.standing.problem {
                NotTaken(words: device.said(problem))
            }
            ForEach(under, id: \.self) { words in
                Text(verbatim: device.said(words)).type(.footnote).foregroundStyle(Paint.muted)
            }
            if let onMac = page.onMac { OnMacView(onMac: onMac) }
        }
    }

    private var under: [String] {
        [giving.standing.note].compactMap(\.self)
            + page.under(giving.way, isAway: isAway && giving.standing.going == nil)
    }
}

/// What's needed to answer an ask from another device than the Mac.
struct Giving {
    /// Which ask it is, for the one that's answered in words.
    var ask: Int?
    var way = AskPage.Way.notYet
    var standing = PhoneAnswers.Standing()
    var give: @MainActor (PhoneAnswers.Given) -> Void = { _ in }
    var wordsChanged: @MainActor (Bool) -> Void = { _ in }
    var isInPrompt = false
    var interaction: AnswerInteraction?

    @MainActor func allows(_ answer: AnswerInteraction.Answer) -> Bool {
        guard let ask else { return true }
        return interaction?.allows(answer, to: ask) ?? true
    }

    init() {}

    @MainActor init(_ ask: ApprovalInfo, in store: FactoryStore) {
        self.ask = ask.id
        interaction = store.answerInteraction
        wordsChanged = { store.answerInteraction.writing(!$0, on: ask.id) }
        way = store.answers.way
        standing = store.answers.standing(of: ask.id, in: store)
        give = { answer in
            guard store.answerInteraction.allows(answer.interaction, to: ask.id) else { return }
            Task { await store.answers.give(answer, to: ask, in: store) }
        }
    }
}

/// Who asks and what, and where it belongs. It opens that place.
private struct AskHead: View {
    let page: AskPage
    let look: Look?
    let talk: Talk?

    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var size
    @Environment(\.isDesk) private var isDesk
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
        let row = isDesk ? AnyLayout(QuestionHeadLayout(flexible: page.bot == nil ? 0 : 1, spacing: Space.m))
            : AnyLayout(HStackLayout(alignment: .top, spacing: Space.m))
        return row {
            if page.bot != nil {
                FaceView(look: look, pixel: Pixel.row).padding(.top, isDesk ? 0 : Space.xs)
            } else if !isDesk {
                LeadSymbol(symbol: .waits, paint: .attention)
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
            .frame(maxWidth: .infinity, minHeight: Space.tap, alignment: isDesk ? .leading : .topLeading)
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
    let giving: Giving
    let isOn: Bool
    @Environment(\.dynamicTypeSize) private var size
    @Environment(\.isDesk) private var isDesk

    private var paired: Bool { giving.isInPrompt && !isDesk }

    @Environment(Whereabouts.self) private var whereabouts

    var body: some View {
        VStack(spacing: Space.s) {
            switch answers {
            case .signed(let yes, let no):
                let layout = paired ? AnyLayout(SignedAnswerLayout(stack: size.isAccessibilitySize))
                    : AnyLayout(VStackLayout(spacing: Space.s))
                layout {
                    answer(yes, .once, isSigned: true)
                    answer(no, .deny, isSigned: true)
                }
            case .choices(let choices):
                ForEach(Array(choices.enumerated()), id: \.offset) { at, choice in
                    Choice(words: choice, isGoing: isGoing(.choice(at + 1))) {
                        giving.give(.choice(at + 1))
                    }
                    .disabled(!giving.allows(.button))
                }
                InWords(isField: choices.isEmpty || giving.isInPrompt, giving: giving, isOn: isOn)
                    .disabled(!giving.allows(.words))
            case .notYet(let card):
                AnswerButton(words: "Not yet") {
                    if giving.allows(.button) { whereabouts.write(on: .card(card)) }
                }
                .disabled(!giving.allows(.button))
            case .mention:
                answer("Seen", .once)
                answer("Dismiss it", .deny)
            }
        }
        .buttonStyle(FaintWhenOff())
        .lighterWhenOver()
        .disabled(!isOn)
    }

    private func answer(
        _ words: String, _ given: PhoneAnswers.Given, isSigned: Bool = false
    ) -> some View {
        AnswerButton(words: words, isSigned: isSigned, paired: paired && isSigned, isGoing: isGoing(given)) {
            giving.give(given)
        }
        .disabled(!giving.allows(.button))
    }

    private func isGoing(_ given: PhoneAnswers.Given) -> Bool { giving.standing.going == given }
}

/// One that's signed asks for your face, and says so before you tap.
struct AnswerButton: View {
    let words: String
    var isSigned = false
    var paired = false
    var isGoing = false
    let act: () -> Void

    @Environment(\.measures) private var measures
    @Environment(\.device) private var device

    var body: some View {
        Button(action: act) {
            HStack(spacing: Space.s) {
                if isGoing {
                    ProgressView().accessibilityHidden(true)
                } else if isSigned {
                    (device == .phone ? SystemSymbol.faceId : .touchId).inButton(measures)
                }
                Text(verbatim: words)
                    .type(.headline)
                    .multilineTextAlignment(.center)
            }
            .foregroundStyle(Paint.text)
            .padding(.vertical, Space.m)
            .padding(.horizontal, paired ? Space.s : Space.xl)
            .frame(maxWidth: .infinity, minHeight: Space.control, maxHeight: paired ? .infinity : nil)
            .background(Paint.raised, in: .rect(cornerRadius: Space.control / 2))
            .contentShape(.rect(cornerRadius: Space.control / 2))
        }
        .buttonStyle(FaintWhenOff(isGoing: isGoing))
        .accessibilityLabel(
            Text(verbatim: isSigned ? device.said("\(words), asks for Face ID") : words))
        .accessibilityValue(isGoing ? Text("Sending") : Text(verbatim: ""))
    }
}

private struct Choice: View {
    let words: String
    let isGoing: Bool
    let act: () -> Void

    var body: some View {
        Button(action: act) {
            HStack(spacing: Space.s) {
                Text(verbatim: words)
                    .type(.body)
                    .foregroundStyle(Paint.text)
                    .frame(maxWidth: .infinity, alignment: .leading)
                if isGoing { ProgressView().accessibilityHidden(true) }
            }
            .padding(.vertical, Space.m)
            .padding(.horizontal, Space.l)
            .frame(minHeight: Space.control)
            .background(Paint.raised, in: .rect(cornerRadius: Corner.box))
        }
        .accessibilityValue(isGoing ? Text("Sending") : Text(verbatim: ""))
    }
}

/// Words of your own: a button, and once it's tapped the field. With no
/// choices it's the field at once.
private struct InWords: View {
    let isField: Bool
    let giving: Giving
    let isOn: Bool

    @State private var text = ""
    @State private var isOpen = false
    @FocusState private var isWriting: Bool
    @Environment(Whereabouts.self) private var whereabouts
    @Environment(\.accessibilityReduceMotion) private var isStill

    /// From here on it says how much there is.
    private static let counts = 3_500

    var body: some View {
        // Off, it's as the choices over it are.
        if isOpen || isField, giving.way != .notYet { field } else { button }
    }

    private var button: some View {
        Button {
            withAnimation(isStill ? nil : Motion.fade) { isOpen = true }
        } label: {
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
            .overlay { edge }
            // It has no ground: without this a tap beside its words would be
            // the choice's over it.
            .contentShape(.rect(cornerRadius: Corner.box))
        }
    }

    private var field: some View {
        let count = text.unicodeScalars.count
        return VStack(alignment: .trailing, spacing: Space.xs) {
            line
                .padding(.leading, Space.l)
                .padding(.trailing, Space.xs)
                .frame(minHeight: Space.control)
                .overlay { edge }
            if count > Self.counts {
                Text(verbatim: "\(count.formatted()) of \(Answering.most.formatted())")
                    .type(.footnote)
                    .foregroundStyle(count > Answering.most ? Paint.bad : Paint.muted)
            }
        }
        // Before it's there, a phone gives it no keyboard.
        .onAppear { if isOpen { isWriting = true } }
        .onChange(of: isWriting) { tell(isWriting) }
        .onChange(of: text.isEmpty, initial: true) { giving.wordsChanged(text.isEmpty) }
        .onDisappear { tell(false); giving.wordsChanged(true) }
    }

    private var line: some View {
        HStack(alignment: .bottom, spacing: 0) {
            TextField("Answer in words", text: $text, axis: .vertical)
                .textFieldStyle(.plain)
                .type(.body)
                .foregroundStyle(Paint.text)
                .focused($isWriting)
                .modifier(WritesOn(isWriting: isWriting))
                .padding(.vertical, Space.m)
            if isGoing {
                ProgressView().frame(width: Space.tap, height: Space.control)
            } else {
                Disc(symbol: .send, spoken: "Send", act: canSend ? { send() } : nil)
                    .frame(height: Space.control)
            }
        }
    }

    /// The dock goes while you write here, and comes back.
    private func tell(_ isWriting: Bool) {
        if isWriting {
            whereabouts.answers = giving.ask
        } else if whereabouts.answers == giving.ask {
            whereabouts.answers = nil
        }
    }

    private var edge: some View {
        RoundedRectangle(cornerRadius: Corner.box).hairline(.edge)
    }

    private var isGoing: Bool {
        if case .words = giving.standing.going { true } else { false }
    }

    private var canSend: Bool {
        isOn && giving.allows(.words) && !text.allSatisfy(\.isWhitespace) && text.unicodeScalars.count <= Answering.most
    }

    private func send() {
        guard canSend else { return }
        isWriting = false
        giving.give(.words(text.trimmingCharacters(in: .whitespacesAndNewlines)))
    }
}

/// Why an answer wasn't taken, in forged's words or the app's.
private struct NotTaken: View {
    let words: String

    @Environment(\.measures) private var measures

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.s) {
            Symbol.failed.drawn(marking: .subheadline, measures)
                .foregroundStyle(Paint.failed)
                .accessibilityHidden(true)
            Text(verbatim: words)
                .type(.subheadline)
                .foregroundStyle(Paint.text)
        }
        .accessibilityElement(children: .combine)
    }
}

/// The chat somebody mentioned you in.
struct OpensChat: View {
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
struct OnMacView: View {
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
