#if os(macOS)
import SwiftUI

/// A sheet that asks one thing: what it's about, and its buttons.
struct DeskAsking<Content: View, Buttons: View>: View {
    @ViewBuilder let content: Content
    @ViewBuilder let buttons: Buttons

    var body: some View {
        VStack(spacing: Space.xl) {
            VStack(spacing: Space.m) { content }
                .multilineTextAlignment(.center)
            HStack(spacing: Space.s) { buttons }
        }
        .frame(width: Desk.alone)
        .padding(Space.xxxl)
        .background(Paint.panel)
    }
}

/// The button that Return presses.
struct DeskGo: View {
    let words: LocalizedStringKey
    let isOn: Bool
    let act: () -> Void

    init(_ words: LocalizedStringKey, isOn: Bool = true, act: @escaping () -> Void) {
        (self.words, self.isOn, self.act) = (words, isOn, act)
    }

    var body: some View {
        Button(words, action: act)
            .buttonStyle(AnswerStyle(isFirst: true))
            .keyboardShortcut(.defaultAction)
            .disabled(!isOn)
    }
}

/// The button that Escape presses.
struct DeskLeave: View {
    let words: LocalizedStringKey
    let act: () -> Void

    init(_ words: LocalizedStringKey, act: @escaping () -> Void) { (self.words, self.act) = (words, act) }

    var body: some View {
        Button(words, action: act).buttonStyle(AnswerStyle()).keyboardShortcut(.cancelAction)
    }
}

/// A key or a password, never shown as you type it.
struct SecretField: View {
    @Binding var text: String
    let name: String

    var body: some View {
        SecureField(text: $text) { Text(verbatim: name).foregroundStyle(Paint.muted) }
            .textFieldStyle(.plain)
            .type(.body)
            .foregroundStyle(Paint.text)
            .padding(.horizontal, Space.l)
            .frame(minHeight: Space.tap)
            .background(Paint.field, in: .capsule)
            .overlay { Capsule().strokeBorder(Paint.fieldEdge, lineWidth: Space.hair) }
            .accessibilityLabel(Text(verbatim: name))
    }
}

extension String {
    var isBlank: Bool { allSatisfy(\.isWhitespace) }
}
#endif
