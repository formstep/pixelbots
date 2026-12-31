import ForgeLink
import ForgeStore
import SwiftUI

/// Takes the pairing code (docs/spec-ios.md §5.1). What's in it is a secret:
/// it goes with the sheet, and VoiceOver never reads it.
struct PasteSheet: View {
    /// How the last pairing failed, where no screen under the sheet says it.
    let ended: PairingEnd?
    let read: (String) -> CodeReading
    let pair: (String) -> Void

    var body: some View {
        Sheet(session: nil, title: Text("Paste the code")) {
            VStack(spacing: Space.m) {
                if let ended { EntryFailure(ended) }
                PasteForm(read: read, pair: pair)
            }
            .padding(.top, Space.s)
            // The cursor's, as in the prompt.
            .tint(Paint.text)
        }
    }
}

struct PasteForm: View {
    let read: (String) -> CodeReading
    let pair: (String) -> Void

    @State private var draft: CodeDraft
    @FocusState private var isWriting: Bool

    init(
        _ draft: CodeDraft = CodeDraft(), read: @escaping (String) -> CodeReading,
        pair: @escaping (String) -> Void
    ) {
        _draft = State(initialValue: draft)
        (self.read, self.pair) = (read, pair)
    }

    var body: some View {
        let reading = read(draft.text)
        let problem = draft.problem(reading)
        VStack(alignment: .leading, spacing: Space.m) {
            CodeField(draft: $draft, reading: reading, isWriting: $isWriting)
            if let problem { Refusal(words: problem) }
            VStack(spacing: Space.s) {
                PasteControl { draft.paste($0) }
                WideButton("Pair", .main) { pair(draft.text) }
                    .disabled(reading != .code)
            }
            .padding(.top, Space.m)
        }
        .onChange(of: isWriting) { if !isWriting { draft.putAway() } }
        .onChange(of: problem) { _, problem in
            if let problem { AccessibilityNotification.Announcement(problem).post() }
        }
    }
}

/// The code as it is, in the monospaced face. It grows to six lines, then
/// scrolls.
private struct CodeField: View {
    @Binding var draft: CodeDraft
    let reading: CodeReading
    let isWriting: FocusState<Bool>.Binding

    @Environment(\.measures) private var measures

    var body: some View {
        let text = Binding(
            get: { draft.text },
            set: { if draft.write($0) { isWriting.wrappedValue = false } })
        TextField(
            "The pairing code", text: text,
            prompt: Text(verbatim: "FORGE1:…").foregroundStyle(Paint.muted), axis: .vertical
        )
        .textFieldStyle(.plain)
        .lineLimit(1...Fixed.codeLines)
        .takesACode()
        .focused(isWriting)
        .font(measures.monoField(.footnote))
        .type(.footnote)
        .foregroundStyle(Paint.text)
        .accessibilityLabel("The pairing code")
        .accessibilityValue(spoken)
        .padding(.vertical, Space.m)
        .padding(.horizontal, Fixed.boxSides)
        .frame(maxWidth: .infinity, minHeight: Fixed.codeField, alignment: .topLeading)
        .contentShape(.rect)
        .onTapGesture { isWriting.wrappedValue = true }
        .overlay {
            RoundedRectangle(cornerRadius: Corner.box)
                .strokeBorder(Paint.edge, lineWidth: Space.hair)
        }
    }

    private var spoken: Text {
        if draft.text.isEmpty { return Text("empty") }
        return reading == .code ? Text("a pairing code") : Text("not a pairing code")
    }
}

/// Why something isn't taken, under it (`.under-answers.refused`).
private struct Refusal: View {
    let words: String

    @Environment(\.measures) private var measures

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.s) {
            Symbol.failed.drawn(marking: .subheadline, measures)
                .foregroundStyle(Paint.failed)
                .accessibilityHidden(true)
            Text(verbatim: words).foregroundStyle(Paint.text)
        }
        .type(.subheadline)
        .accessibilityElement(children: .combine)
    }
}
