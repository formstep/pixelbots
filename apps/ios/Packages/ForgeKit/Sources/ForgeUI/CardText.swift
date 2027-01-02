import ForgeText
import ForgeWire
import SwiftUI

// What a card asks for: the card's own text and no message (apps/ios/DESIGN.md,
// A card's text).

/// Who wrote it.
struct Written: Equatable {
    let by: Actor
    let hasKnownAuthor: Bool

    /// What VoiceOver says before the text.
    var spoken: String {
        guard hasKnownAuthor else { return "What the card asks for" }
        let who =
            switch by {
            case .you: "you"
            case .bot(let bot): inALine(bot)
            case .forge: "Pixelbots"
            case .other: Self.someone
            }
        return "What the card asks for, written by \(who)"
    }

    static let someone = "someone"
}

extension CardDetail {
    var written: Written {
        Written(by: asksFor == nil ? .other("") : descriptionBy, hasKnownAuthor: asksFor != nil)
    }

    /// The request under a finished result. The result's headline is never
    /// a substitute for the card's own title when there is no description.
    func request(showingResult: Bool) -> String? {
        asksFor ?? (showingResult && !card.title.allSatisfy(\.isWhitespace) ? card.title : nil)
    }

    /// Its text. None if it has none, or nothing but spaces.
    var asksFor: String? {
        card.description.flatMap { $0.allSatisfy(\.isWhitespace) ? nil : $0 }
    }
}

extension MarkdownStyle {
    /// Yours is set in the sans, and so is Forge's. Whoever else wrote it, it
    /// looks as what a bot writes.
    static func asked(by actor: Actor, naming bots: Set<String>) -> MarkdownStyle {
        switch actor {
        case .you: MarkdownStyle(face: .body, bots: bots, hasChatLeading: true)
        case .forge: MarkdownStyle(face: .body, hasChatLeading: true)
        case .bot, .other: .read
        }
    }
}

/// Attribute the request to its author. VoiceOver also identifies your own words.
struct WrittenBy: View {
    let written: Written
    let looks: Looks
    /// On a detail page, keep the spoken attribution ahead of Markdown
    /// headings while placing the visible credit after the description.
    enum Placement { case above, introduction, footer }
    var placement: Placement = .above

    @Environment(\.measures) private var measures

    var body: some View {
        if placement == .footer {
            if written.hasKnownAuthor, written.by != .you {
                attribution.padding(.top, Space.s).accessibilityHidden(true)
            }
        } else if placement == .introduction || !written.hasKnownAuthor || written.by == .you {
            heard(Color.clear.frame(height: measures.line))
                .padding(.bottom, -measures.line)
        } else {
            heard(attribution).padding(.bottom, Space.m)
        }
    }

    @ViewBuilder private var attribution: some View {
        switch written.by {
        case .you:
            EmptyView()
        case .bot(let bot):
            let look = looks[bot]
            let name = Text(verbatim: inALine(bot))
                .foregroundStyle(look.map { Paint($0.hue) } ?? .muted)
            drawn(Text("Written by \(name)")) { InlineFace(look: look, face: .subheadline) }
        case .other:
            drawn(Text("Written by \(Written.someone)")) { InlineFace(look: nil, face: .subheadline) }
        case .forge:
            drawn(Text("Written by Pixelbots")) {}
        }
    }

    private func drawn(_ who: Text, @ViewBuilder mark: () -> some View) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.s) {
            mark()
            who.foregroundStyle(Paint.muted)
        }
        .type(.subheadline)
    }

    private func heard(_ content: some View) -> some View {
        content
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(verbatim: written.spoken))
            .accessibilityAddTraits(.isHeader)
            // Over every heading in a text, which may say the same words.
            .accessibilityHeading(.h1)
    }
}

/// What to know before granting a pixelbot access.
struct WarningLine: View {
    let words: String

    @Environment(\.measures) private var measures

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.s) {
            Symbol.warns.drawn(marking: .subheadline, measures)
                .foregroundStyle(Paint.bad)
            Text(verbatim: words)
                .foregroundStyle(Paint.text)
        }
        .type(.subheadline)
    }
}

/// A piece of a card's text in its chat. Who wrote it is over the first, and
/// under the last is the way to the rest and the line that ends the card.
struct CardTextPiece: View {
    let reading: Reading
    let piece: Int
    let written: Written
    let looks: Looks
    let bots: Set<String>
    let cards: Set<Int>
    /// Whether anything stands under the text.
    let isParted: Bool
    let focus: AccessibilityFocusState<String?>.Binding
    let showAll: () -> Void

    var body: some View {
        let isLast = piece == reading.pieces.count - 1
        VStack(alignment: .leading, spacing: 0) {
            if piece == 0 {
                WrittenBy(written: written, looks: looks)
                    .accessibilityFocused(focus, equals: PreviousMessage.description)
            }
            MarkdownPiece(
                reading: reading, parts: reading.pieces[piece], cards: cards,
                style: .asked(by: written.by, naming: bots)
            )
            .equatable()
            if isLast {
                if let count = reading.cutFrom { ShowAllCharacters(count: count, open: showAll) }
                if isParted { CardEnd().padding(.top, Space.xxl) }
            }
        }
        .padding(.bottom, isLast ? Space.xxl : 0)
    }
}

/// Where the card ends and what's said on it begins: from one edge of the
/// screen to the other. A `---` in a text stops at the margins. The line under
/// a wide table's head can come to both edges once the table is scrolled, but
/// that one is muted and has the head right over it.
private struct CardEnd: View {
    @Environment(\.outlineWidth) private var ruleWidth
    @Environment(\.isDesk) private var isDesk

    var body: some View {
        // In a window the page has no edges to go to.
        Rectangle()
            .fill(isDesk ? Paint.raised : .edge)
            .frame(height: ruleWidth)
            .padding(.horizontal, isDesk ? 0 : -Space.margin)
            .accessibilityHidden(true)
    }
}
