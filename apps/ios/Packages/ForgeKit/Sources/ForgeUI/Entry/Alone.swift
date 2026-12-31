import SwiftUI

/// A screen with one thing on it: what it says in the upper half, its
/// buttons at the foot (apps/ios/DESIGN.md, First run). Words that don't fit,
/// as forged's may not, scroll.
struct Alone<Content: View, Foot: View>: View {
    /// Whether it begins right under a bar, as the finder does.
    var isHigh = false
    @ViewBuilder let content: Content
    @ViewBuilder let foot: Foot

    /// The screen's height, and what of it is safe.
    @State private var whole: CGFloat = 0
    @State private var room: CGFloat = 0

    var body: some View {
        ScrollView {
            VStack(spacing: 0) {
                VStack(spacing: Space.m) { content }
                    .multilineTextAlignment(.center)
                    .padding(.top, isHigh ? Space.s + Space.xxl : whole * Fixed.aloneTop)
                Spacer(minLength: Space.xxl)
                VStack(spacing: Space.s) { foot }
            }
            .padding(.horizontal, Space.xxxl)
            .padding(.bottom, Space.xxl)
            .frame(maxWidth: .infinity, minHeight: room)
        }
        .scrollBounceBehavior(.basedOnSize)
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { room = $0 }
        .onGeometryChange(for: CGFloat.self) {
            $0.size.height + $0.safeAreaInsets.top + $0.safeAreaInsets.bottom
        } action: {
            whole = $0
        }
        .background(Paint.canvas)
    }
}

/// The one line such a screen begins with.
struct AloneTitle: View {
    let words: LocalizedStringKey

    init(_ words: LocalizedStringKey) { self.words = words }

    var body: some View {
        Text(words)
            .type(.title2)
            .foregroundStyle(Paint.text)
            .padding(.top, Space.s)
            .accessibilityAddTraits(.isHeader)
    }
}

/// The muted sentence under it. What's to be typed on the Mac is between
/// backticks.
struct AloneWords: View {
    let words: String

    @Environment(\.measures) private var measures

    init(_ words: String) { self.words = words }

    var body: some View {
        Text.coded(words, measures, in: .body, apart: .text)
            .type(.body)
            .foregroundStyle(Paint.muted)
            .accessibilityLabel(Text(verbatim: words.spoken))
    }
}

/// The symbol over the line.
struct AloneSymbol: View {
    let symbol: Symbol

    init(_ symbol: Symbol) { self.symbol = symbol }

    var body: some View {
        symbol.drawn(Fixed.aloneSymbol)
            .foregroundStyle(Paint.muted)
            .accessibilityHidden(true)
    }
}

/// The app's mark.
struct AppMark: View {
    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Fixed.markCorner)
        RoundedRectangle(cornerRadius: Fixed.diamondCorner)
            .fill(Paint.accentFill)
            .frame(width: Fixed.diamond, height: Fixed.diamond)
            .rotationEffect(.degrees(45))
            .frame(width: Fixed.mark, height: Fixed.mark)
            .background(Paint.panel, in: shape)
            .overlay { shape.strokeBorder(Paint.fieldEdge, lineWidth: Space.hair) }
            .accessibilityElement()
            .accessibilityLabel("Forge")
            .accessibilityAddTraits(.isImage)
    }
}
