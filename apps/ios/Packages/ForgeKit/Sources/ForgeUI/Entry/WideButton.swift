import SwiftUI

/// A button from edge to edge (apps/ios/DESIGN.md, Buttons).
struct WideButton: View {
    enum Kind {
        case standard
        /// The one forward button of a first-run screen.
        case main
        /// The way out beside it.
        case plain
        case destructive
    }

    let words: LocalizedStringKey
    var kind = Kind.standard
    /// Before the words. VoiceOver passes over it.
    let symbol: Symbol?
    let act: () -> Void

    @Environment(\.measures) private var measures

    init(
        _ words: LocalizedStringKey, _ kind: Kind = .standard, symbol: Symbol? = nil,
        act: @escaping () -> Void
    ) {
        (self.words, self.kind, self.symbol, self.act) = (words, kind, symbol, act)
    }

    var body: some View {
        let face = kind == .plain ? Typeface.body : .headline
        Button(action: act) {
            HStack(spacing: Space.s) {
                if let symbol {
                    symbol.drawn(beside: face, measures).accessibilityHidden(true)
                }
                Text(words)
            }
            .type(face)
            .multilineTextAlignment(.center)
            .foregroundStyle(ink)
            .padding(.vertical, Space.m)
            .padding(.horizontal, Space.xl)
            .frame(maxWidth: .infinity, minHeight: Space.control)
            .background { if let ground { shape.fill(ground) } }
            .contentShape(shape)
        }
        .buttonStyle(FaintWhenOff())
    }

    private var shape: some Shape { .rect(cornerRadius: Space.control / 2) }

    private var ink: Paint {
        switch kind {
        case .standard, .plain: .text
        case .main: .onAccent
        case .destructive: .bad
        }
    }

    private var ground: Paint? {
        switch kind {
        case .standard: .raised
        case .main: .accentFill
        case .plain, .destructive: nil
        }
    }
}
