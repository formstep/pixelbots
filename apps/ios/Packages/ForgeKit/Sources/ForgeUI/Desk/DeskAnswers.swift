#if os(macOS)
import ForgeStore
import ForgeText
import ForgeWire
import SwiftUI

/// An ask whole and its answers, on a panel: on the page of what waits, and
/// in the chat it arose in.
struct DeskAsk: View {
    let info: ApprovalInfo
    let store: FactoryStore
    let seen: Seen
    var body: some View {
        QuestionAsk(info: info, store: store, seen: seen, room: Desk.leastWindow.height - Space.xxxl)
            .padding(Space.xl)
            .background(Paint.panel, in: .rect(cornerRadius: Corner.bubble))
    }
}

/// The answers to an ask, after all they cover.
struct DeskAnswers: View {
    let info: ApprovalInfo
    let store: FactoryStore
    var isOn = true
    /// Re-read at dispatch, including from a popover that was already open.
    var accepts: @MainActor () -> Bool = { true }
    var wordsChanged: (Bool) -> Void = { _ in }
    var answered: (String, Int?) -> Void = { _, _ in }

    /// Off for a moment after it came, so that no click meant for another ask
    /// in its place answers it.
    @State private var isReady = false
    /// The command as you changed it.
    @State private var command: String?
    @State private var words = ""
    @State private var isSending = false
    @State private var problem: String?
    @State private var isKeeping = false
    @State private var isWritingText = false
    @Environment(\.accessibilityReduceMotion) private var isStill

    var body: some View {
        let takes = Answering(info)
        VStack(alignment: .leading, spacing: Space.m) {
            ForEach(Array(takes.choices.enumerated()), id: \.offset) { at, choice in
                DeskChoice(number: at + 1, words: choice) {
                    give(said: "You chose \(choice)") { await store.answer(question: info.id, choice: at + 1) }
                }
                .disabled(!store.answerInteraction.allows(.button, to: info.id))
            }
            if let command {
                DeskField(
                    text: Binding { command } set: { self.command = $0 }, hint: "The command to run instead",
                    isCode: true)
            }
            buttons(takes)
                .disabled(!store.answerInteraction.allows(.button, to: info.id))
            if let its = takes.words {
                DeskField(text: $words, hint: its.hint, submits: !isPermission) { say(its) }
                    .disabled(!store.answerInteraction.allows(.words, to: info.id))
            }
            if words.unicodeScalars.count > Answering.most {
                FailureLine(words: "That's more than \(Answering.most.formatted()) characters.")
            }
            if let problem { FailureLine(words: flowing(problem)) }
            ForEach(takes.under, id: \.self) { line in
                Text(verbatim: line).type(.footnote).foregroundStyle(Paint.muted)
            }
        }
        .disabled(isSending || !isOn || !isReady || store.answerInteraction.isEnlarged)
        .task(id: info) {
            isReady = false
            try? await Task.sleep(for: Desk.rest)
            if !Task.isCancelled { isReady = true }
        }
        .onChange(of: words.isEmpty && (command?.isEmpty ?? true), initial: true) { _, empty in
            wordsChanged(empty)
        }
        .onChange(of: words.isEmpty, initial: true) { _, empty in
            store.answerInteraction.writing(!empty, on: info.id)
        }
        .onDisappear { store.answerInteraction.writing(false, on: info.id) }
        .sheet(isPresented: $isWritingText) { DeskProposal(id: info.id, store: store) }
    }

    private func buttons(_ takes: Answering) -> some View {
        Flowing {
            if let yes = takes.yes {
                Button(command == nil ? yes : "Allow yours once") {
                    let doneCard: Int? = if case .done(let done) = info.ask { done.card } else { nil }
                    give(said: "You answered \(who): \(yes)", doneCard: doneCard) {
                        await store.answer(info.id, .once, command: edited)
                    }
                }
                .buttonStyle(AnswerStyle())
                .disabled(command?.allSatisfy(\.isWhitespace) == true)
            }
            if let no = takes.no {
                Button(no) { give(said: "You answered \(who): \(no)") { await store.answer(info.id, .deny) } }
                    .buttonStyle(AnswerStyle())
            }
            // A rule is of the command as it was asked.
            if let keeps = takes.keeps, command == nil {
                Button { isKeeping = true } label: {
                    HStack(spacing: Space.xs) {
                        Text("More")
                        Symbol.menu.drawn(Desk.icon)
                    }
                }
                .buttonStyle(AnswerStyle())
                .popover(isPresented: $isKeeping, arrowEdge: .bottom) {
                    DeskKeeps(keeps: keeps) { scope in
                        isKeeping = false
                        give(said: "You allowed \(who) more") {
                            await store.answer(info.id, scope)
                        }
                    }
                }
            }
            switch takes.edits {
            case .command(let asked):
                Button(command == nil ? "Edit" : "Don't edit") {
                    withAnimation(isStill ? nil : Desk.moves) { command = command == nil ? asked : nil }
                }
                .buttonStyle(AnswerStyle(isQuiet: true))
            case .text:
                Button("Edit it first") { isWritingText = true }
                    .buttonStyle(AnswerStyle(isQuiet: true))
            case nil: EmptyView()
            }
            if isSending { ProgressView().controlSize(.small) }
        }
    }

    /// Only one that's another command goes along.
    private var edited: String? {
        guard let command, case .command(let asked) = Answering(info).edits, command != asked else { return nil }
        return command.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private func say(_ its: Answering.Words) {
        let said = words.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !said.isEmpty, words.unicodeScalars.count <= Answering.most else { return }
        give(said: "You answered \(who) in your own words", kind: .words) {
            switch its {
            case .answer: await store.answer(question: info.id, words: said)
            case .why, .missing: await store.answer(info.id, .deny, words: said)
            }
        }
    }

    private var who: String { info.requestedBy == "forge" ? "Pixelbots" : inALine(info.requestedBy) }

    private var isPermission: Bool {
        if case .permission = info.ask { true } else { false }
    }

    private func give(
        said: String, kind: AnswerInteraction.Answer = .button, doneCard: Int? = nil,
        _ answer: @escaping @MainActor () async -> String?
    ) {
        // Check again here: accessibility and an already-open More popover
        // must not bypass what the visible controls refuse.
        guard store.answerInteraction.allows(kind, to: info.id),
            accepts(), isOn, isReady, !isSending, store.isConnected,
            store.asks.value?.contains(info) == true else { return }
        isSending = true
        Task {
            problem = await answer()
            if problem == nil { answered(said, doneCard) }
            isSending = false
        }
    }
}

/// What a yes can keep, with the rule itself, letter for letter.
private struct DeskKeeps: View {
    let keeps: Answering.Keeps
    let choose: (DeskAnswerParams.Answer) -> Void

    @Environment(\.measures) private var measures

    var body: some View {
        VStack(alignment: .leading, spacing: Space.m) {
            VStack(alignment: .leading, spacing: Space.xs) {
                ForEach(keeps.rules, id: \.self) { rule in
                    CommandView(command: rule)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(Space.m)
            .background(Paint.canvas, in: .rect(cornerRadius: Corner.box))
            if let covers = keeps.covers {
                Text(verbatim: covers).type(.footnote).foregroundStyle(Paint.muted)
            }
            VStack(spacing: Desk.divide) {
                row(.run, "For this run", "Until \(keeps.bot) is done with it")
                row(.mac, "Always on this Mac", "For \(keeps.bot), whatever it works on")
                row(.team, "Always, on every Mac", "Suggests it for \(keeps.bot)'s file in Git")
            }
        }
        .padding(Space.m)
        .frame(width: Desk.models)
    }

    private func row(
        _ scope: DeskAnswerParams.Answer, _ name: LocalizedStringKey, _ about: String
    ) -> some View {
        Button { choose(scope) } label: {
            VStack(alignment: .leading, spacing: 0) {
                Text(name).type(.body).foregroundStyle(Paint.text)
                Text(verbatim: about).type(.footnote).foregroundStyle(Paint.muted)
            }
            .padding(.vertical, Desk.divide)
        }
        .buttonStyle(DeskRowStyle())
    }
}

/// One of a question's answers.
private struct DeskChoice: View {
    let number: Int
    let words: String
    let choose: () -> Void

    var body: some View {
        Button(action: choose) {
            HStack(alignment: .firstTextBaseline, spacing: Space.m) {
                Text(verbatim: "\(number)").type(.subheadline).foregroundStyle(Paint.muted)
                Text(verbatim: words).type(.body).foregroundStyle(Paint.text)
                    .multilineTextAlignment(.leading)
                Spacer(minLength: 0)
            }
            .padding(.vertical, Space.m)
            .padding(.horizontal, Space.l)
            .background(Paint.raised, in: .rect(cornerRadius: Corner.box))
            .lighterWhenOver(in: .rect(cornerRadius: Corner.box))
            .contentShape([.interaction, .focusEffect], .rect(cornerRadius: Corner.box))
        }
        .buttonStyle(FaintWhenOff())
    }
}

/// A field for words of your own, which Return sends where there's somebody
/// to send them to.
struct DeskField: View {
    @Binding var text: String
    let hint: String
    var isCode = false
    /// VoiceOver says only whether something is there.
    var isSecret = false
    /// Return in a permission's own-words field answers nothing.
    var submits = true
    var send: (() -> Void)?

    @Environment(\.measures) private var measures

    var body: some View {
        HStack(alignment: .bottom, spacing: 0) {
            TextField(text: $text, axis: .vertical) {
                Text(verbatim: hint).foregroundStyle(Paint.muted)
            }
            .textFieldStyle(.plain)
            .lineLimit(1...6)
            .font(isCode ? measures.mono(.callout) : nil)
            .type(isCode ? .callout : .body)
            .foregroundStyle(Paint.text)
            .modifier(KeptSecret(isOn: isSecret, isEmpty: text.isEmpty))
            .accessibilityLabel(Text(verbatim: hint))
            .onSubmit { if submits && canSend { send?() } }
            .padding(.vertical, Space.m)
            .padding(.leading, Space.l)
            .padding(.trailing, send == nil ? Space.l : 0)
            if let send, canSend {
                Disc(symbol: .send, spoken: "Send", act: send).transition(.opacity)
            }
        }
        .frame(minHeight: Space.tap)
        .modifier(PromptGround(corner: Space.tap / 2))
        .animation(Desk.quick, value: canSend)
    }

    private var canSend: Bool { !text.allSatisfy(\.isWhitespace) }
}

private struct KeptSecret: ViewModifier {
    let isOn: Bool
    let isEmpty: Bool

    func body(content: Content) -> some View {
        if isOn {
            content.accessibilityValue(isEmpty ? Text("empty") : Text("a code"))
        } else {
            content
        }
    }
}

/// The text a bot proposes, to change before you say yes to it.
private struct DeskProposal: View {
    let id: Int
    let store: FactoryStore

    @State private var file = ""
    @State private var text: String?
    @State private var problem: String?
    @State private var isSaving = false
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        DeskEditor(name: inALine(file), text: $text, problem: problem, isSaving: isSaving) {
        } save: {
            save()
        }
        .task {
            switch await store.proposal(id) {
            case .success(let read): (file, text) = (read.file, read.content)
            case .failure(let why): problem = why.said
            }
        }
    }

    private func save() {
        guard let text else { return }
        isSaving = true
        Task {
            problem = await store.write(text, proposal: id)
            isSaving = false
            if problem == nil { dismiss() }
        }
    }
}

/// A sheet with a text to change. There's no text until it was read.
struct DeskEditor<Under: View>: View {
    let name: String
    @Binding var text: String?
    let problem: String?
    let isSaving: Bool
    @ViewBuilder let under: Under
    let save: () -> Void

    @Environment(\.dismiss) private var dismiss
    @Environment(\.measures) private var measures

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            SheetHead(name: "\(name)") { under }
            if let whole = Binding($text) {
                TextEditor(text: whole)
                    .font(measures.mono(.callout))
                    .scrollContentBackground(.hidden)
                    .padding(Space.m)
                    .background(Paint.field, in: .rect(cornerRadius: Corner.box))
            } else if problem == nil {
                ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            if let problem { FailureLine(words: flowing(problem)) }
            SheetFoot {
                DeskLeave("Cancel") { dismiss() }
                Button("Save", action: save)
                    .buttonStyle(AnswerStyle(isFirst: true))
                    .keyboardShortcut("s")
                    .disabled(text == nil || isSaving)
            }
        }
        .padding(Space.xl)
        .frame(width: Desk.editor.width, height: Desk.editor.height)
        .background(Paint.panel)
    }
}

/// Buttons beside each other, and in the next line what has no room.
struct Flowing: Layout {
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let places = places(in: proposal.width ?? .infinity, subviews)
        return CGSize(
            width: places.map(\.maxX).max() ?? 0, height: places.map(\.maxY).max() ?? 0)
    }

    func placeSubviews(
        in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()
    ) {
        for (view, place) in zip(subviews, places(in: bounds.width, subviews)) {
            view.place(
                at: CGPoint(x: bounds.minX + place.minX, y: bounds.minY + place.minY),
                proposal: ProposedViewSize(place.size))
        }
    }

    private func places(in width: CGFloat, _ subviews: Subviews) -> [CGRect] {
        var (x, y, high): (CGFloat, CGFloat, CGFloat) = (0, 0, 0)
        return subviews.map { view in
            let natural = view.sizeThatFits(.unspecified)
            let size = view.sizeThatFits(ProposedViewSize(width: min(width, natural.width), height: nil))
            if x > 0, x + size.width > width { (x, y, high) = (0, y + high + Space.s, 0) }
            defer { (x, high) = (x + size.width + Space.s, max(high, size.height)) }
            return CGRect(origin: CGPoint(x: x, y: y), size: size)
        }
    }
}
#endif
