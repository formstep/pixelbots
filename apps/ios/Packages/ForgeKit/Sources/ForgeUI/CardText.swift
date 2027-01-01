import ForgeText
import ForgeWire
import SwiftUI

// What a card asks for: the card's own text and no message (apps/ios/DESIGN.md,
// A card's text).

/// Who wrote it.
struct Written: Equatable {
    let by: Actor
    /// Whether the Mac says that a run that had read content from outside
    /// wrote on the card. One that says nothing doesn't say it's clean, and
    /// neither does the app.
    let isTainted: Bool
    let hasKnownAuthor: Bool

    init(by: Actor, isTainted: Bool, hasKnownAuthor: Bool = true) {
        (self.by, self.isTainted, self.hasKnownAuthor) = (by, isTainted, hasKnownAuthor)
    }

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
        let says = "What the card asks for, written by \(who)"
        return warns ? "\(says). \(Self.warning)" : says
    }

    /// It isn't said over a text that no run wrote: it stands under the
    /// title then.
    var warns: Bool { isTainted && ![.you, .forge].contains(by) }

    static let someone = "someone"
    static let warning = "A run that read content from outside wrote on this card"
    static let warnsOfTitle = "A run that read content from outside wrote its title"
}

extension CardDetail {
    var written: Written {
        Written(by: asksFor == nil ? .other("") : descriptionBy, isTainted: tainted ?? false,
                hasKnownAuthor: asksFor != nil)
    }

    /// The warning under its title, where none stands over its text. A text
    /// that a bot wrote any of stays that bot's, so with one of yours or
    /// Forge's under it, what such a run wrote was the title.
    var titleWarning: String? {
        guard tainted == true else { return nil }
        guard asksFor != nil else { return Written.warning }
        return switch written.by {
        case .you, .forge: Written.warnsOfTitle
        case .bot, .other: nil
        }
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

/// Over a card's text: who wrote it, and the warning. Over yours nothing is
/// drawn, and it's heard all the same.
struct WrittenBy: View {
    let written: Written
    let looks: Looks

    @Environment(\.measures) private var measures

    var body: some View {
        if !written.hasKnownAuthor {
            heard(Color.clear.frame(height: measures.line))
                .padding(.bottom, -measures.line)
        } else {
            attribution
        }
    }

    @ViewBuilder private var attribution: some View {
        switch written.by {
        case .you:
            // On the text's first line, so that it takes no room.
            heard(Color.clear.frame(height: measures.line))
                .padding(.bottom, -measures.line)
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
        heard(
            VStack(alignment: .leading, spacing: Space.xs) {
                HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                    mark()
                    who.foregroundStyle(Paint.muted)
                }
                if written.warns {
                    // As wide as a face, so both lines' words have one edge.
                    WarningLine(
                        words: Written.warning,
                        markWidth: CGFloat(Pixels.width) * measures.pixel(beside: .subheadline))
                }
            }
            .type(.subheadline)
        )
        .padding(.bottom, Space.m)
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

/// What to know before you trust or do something: that a run which had read
/// content from outside wrote a text, or what a bot from a template would have.
struct WarningLine: View {
    let words: String
    var markWidth: CGFloat?

    @Environment(\.measures) private var measures

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.s) {
            Symbol.warns.drawn(marking: .subheadline, measures)
                .foregroundStyle(Paint.bad)
                .frame(width: markWidth)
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
    @Environment(\.isDesk) private var isDesk

    var body: some View {
        // In a window the page has no edges to go to.
        Rectangle()
            .fill(isDesk ? Paint.raised : .edge)
            .frame(height: Space.hair)
            .padding(.horizontal, isDesk ? 0 : -Space.margin)
            .accessibilityHidden(true)
    }
}
