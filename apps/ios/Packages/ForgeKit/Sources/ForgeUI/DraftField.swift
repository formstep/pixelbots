#if os(macOS)
import AppKit
#endif
import SwiftUI

/// The draft's text measures its viewport. A native field can keep its old
/// ideal height after the font changes, even though its own text needs the
/// new height. Measuring the text keeps the field, focus and selection intact.
struct DraftField: View {
    @Binding var text: String
    let hint: Hint
    let lines: Int
    var isWriting: FocusState<Bool>.Binding

    @Environment(\.measures) private var measures
    @Environment(\.isDesk) private var isDesk

    var body: some View {
        #if os(iOS)
        native
        #else
        if isDesk {
            native
        } else {
            // The picture tests' alone. The native iOS regressions check the
            // actual SwiftUI editor, not this stand-in.
            MacDraft(text: $text, hint: hint, lines: lines, isWriting: isWriting)
                .focused(isWriting)
                .accessibilityLabel(Text(verbatim: hint.spoken))
                .frame(height: text.isEmpty ? measures.line : nil, alignment: .top)
        }
        #endif
    }

    private var native: some View {
        Text(verbatim: text.isEmpty ? " " : text)
            .type(.body)
            .lineLimit(1...lines)
            .fixedSize(horizontal: false, vertical: true)
            .hidden()
            .accessibilityHidden(true)
            .frame(maxWidth: .infinity, alignment: .leading)
            .frame(height: text.isEmpty ? measures.line : nil, alignment: .top)
            .overlay(alignment: .topLeading) {
                TextField("", text: $text, axis: .vertical)
                    .textFieldStyle(.plain)
                    .type(.body)
                    .foregroundStyle(Paint.text)
                    // The viewport limits the field, not its native line
                    // cap: that cap counts the font's lines, which can be
                    // shorter than the exact line height of Body.
                    .lineLimit(nil)
                    .focused(isWriting)
                    .modifier(WritesOn(isWriting: isWriting.wrappedValue))
                    .frame(maxHeight: .infinity, alignment: .top)
                    .accessibilityLabel(Text(verbatim: hint.spoken))
            }
    }
}

/// A Mac selects a field's whole text when it's given the keyboard, and the
/// next key would replace what's there: a command, or your own draft.
private struct WritesOn: ViewModifier {
    let isWriting: Bool

    func body(content: Content) -> some View {
        #if os(macOS)
            content.onChange(of: isWriting, initial: true) {
                guard isWriting else { return }
                Task {
                    guard let field = NSApp.keyWindow?.firstResponder as? NSTextView else { return }
                    let all = NSRange(location: 0, length: field.string.utf16.count)
                    if field.selectedRange() == all, all.length > 0 {
                        field.setSelectedRange(NSRange(location: all.length, length: 0))
                    }
                }
            }
        #else
            content
        #endif
    }
}
