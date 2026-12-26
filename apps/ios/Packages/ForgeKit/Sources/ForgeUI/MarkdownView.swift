import ForgeText
import SwiftUI

// A bot's message as the Mac's reader reads it (docs/spec-ios.md §8.6): each
// line, code block and table is a view of its own.

/// A bot's words, whole. They're read anew only when they change.
struct MarkdownView: View, Equatable {
    let text: String
    /// The cards it may name, which open.
    var cards: Set<Int> = []

    var body: some View {
        let reading = Reading(text)
        MarkdownPiece(reading: reading, parts: 0..<reading.parts.count, cards: cards)
    }
}

/// Some of a reading's parts, one under the other. With the piece before it
/// right over it, it's as if they were one.
struct MarkdownPiece: View, Equatable {
    let reading: Reading
    let parts: Range<Int>
    var cards: Set<Int> = []

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(parts, id: \.self) { at in
                view(reading.parts[at], hasCaret: at == reading.caret)
                    .padding(.top, reading.parts[at].gap)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    @ViewBuilder
    private func view(_ part: MarkdownPart, hasCaret: Bool) -> some View {
        let markup = reading.markup
        switch part.block {
        case .line(let line):
            LineView(markup: markup, line: line, level: part.level, cards: cards, hasCaret: hasCaret)
        case .fence(let fence): CodeBlock(markup: markup, fence: fence, hasCaret: hasCaret)
        case .table(let table): TableView(markup: markup, table: table, cards: cards)
        }
    }
}

extension Markup.Block {
    var isEmptyFence: Bool {
        if case .fence(let fence) = self { fence.code.allSatisfy(\.isEmpty) } else { false }
    }
}

/// A block, with how far it stands from the one over it and how deep in the
/// lists around it.
struct MarkdownPart: Hashable {
    let block: Markup.Block
    var gap: CGFloat = 0
    var level = 0

    /// The blank lines between blocks are room, not blocks.
    static func all(of markup: Markup) -> [MarkdownPart] {
        var parts: [MarkdownPart] = []
        var hangs: [Int] = []
        var wasBlank = false
        for block in markup.blocks {
            var part = MarkdownPart(block: block)
            if case .line(let line) = block {
                if line.isBlank {
                    wasBlank = true
                    continue
                }
                // A marker's own column says which items it's in; a line that
                // goes on stands under its item's words.
                while let last = hangs.last, last > line.indent { hangs.removeLast() }
                part.level = hangs.count
                if line.isItem { hangs.append(line.hang) }
            }
            if let before = parts.last {
                part.gap = wasBlank || before.isApart || part.isApart ? Space.m : 0
            }
            wasBlank = false
            parts.append(part)
        }
        return parts
    }

    /// Code, a table, a heading and a rule always stand apart.
    private var isApart: Bool {
        if case .line(let line) = block { line.isHeading || line.rule != nil } else { true }
    }
}

extension Markup.Line {
    fileprivate var isItem: Bool { pieces.first?.look.voice == .marker }
}

// MARK: A line

private struct LineView: View {
    let markup: Markup
    let line: Markup.Line
    let level: Int
    let cards: Set<Int>
    let hasCaret: Bool

    // Never the whole environment: something in it changes at each turn of
    // the chat, and every line of it would be made anew.
    @Environment(\.measures) private var measures
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        let words = words(Ink(markup: markup, cards: cards, measures: measures, scheme: scheme))
        // A question on every line would cost a long chat more than its words.
        if words.runs.contains(where: { $0.link != nil }) {
            line(words).modifier(AsksToOpen())
        } else {
            line(words)
        }
    }

    private func line(_ words: AttributedString) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 0) {
            if let marker {
                Text(verbatim: marker)
                    .foregroundStyle(Paint.muted)
                    .frame(minWidth: Space.xl, alignment: .leading)
                    .accessibilityHidden(marker == Self.bullet)
            }
            if line.rule == .across {
                Rectangle()
                    .fill(Paint.muted)
                    .frame(height: Space.hair)
                    .accessibilityHidden(true)
            } else {
                let paint = line.quote == nil ? Paint.text : .muted
                // What's still being written can't be selected: the caret
                // would be copied, and heard, with it.
                if hasCaret {
                    Text(words).withCaret(measures.body.size)
                        .foregroundStyle(paint)
                        .accessibilityRepresentation { Text(words) }
                } else {
                    Text(words).foregroundStyle(paint).textSelection(.enabled)
                }
            }
        }
        .type(.reading)
        .tint(Paint.markLink)
        .padding(.leading, CGFloat(level) * Space.xl)
        .padding(.leading, CGFloat(line.quote?.levels ?? 0) * Space.m)
        .overlay(alignment: .leading) {
            if line.quote != nil {
                Rectangle().fill(Paint.edge).frame(width: Space.hair)
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(line.isHeading ? .isHeader : [])
    }

    /// It says nothing, so it isn't heard. A number is.
    private static let bullet = "•"

    /// A bullet for a dash, and a number as it's written.
    private var marker: String? {
        guard let first = line.pieces.first, first.look.voice == .marker else { return nil }
        let written = markup.text(first.at)
        return ["-", "*", "+"].contains(written) ? Self.bullet : "\(written) "
    }

    private func words(_ ink: Ink) -> AttributedString {
        let pieces = marker == nil ? line.pieces : Array(line.pieces.dropFirst())
        return ink.words(pieces, trims: marker != nil)
    }
}

extension Text {
    /// A caret after what's written, held to the last character, so it never
    /// stands on a line alone. It isn't to be heard: what shows it says the
    /// words alone.
    fileprivate func withCaret(_ size: CGFloat) -> Text {
        let caret = Text(Self.caret(size)).baselineOffset(-size * Fixed.caretDrop)
        return Text("\(self)\u{2060}\(caret)")
    }

    private static func caret(_ size: CGFloat) -> Image {
        let (wide, high) = (Fixed.caret.width * size, Fixed.caret.height * size)
        let room = Fixed.caretRoom
        return Image(size: CGSize(width: room + wide, height: high)) { context in
            let block = CGRect(x: room, y: 0, width: wide, height: high)
            context.fill(
                RoundedRectangle(cornerRadius: Fixed.caretCorner).path(in: block),
                with: .foreground)
        }
        .renderingMode(.template)
    }
}

/// How the pieces of a line are drawn.
@MainActor
struct Ink {
    let markup: Markup
    let cards: Set<Int>
    let measures: Measures
    let scheme: ColorScheme

    /// What a tap on a card's number opens, as an address.
    private static let card = "forge-card"

    /// The card an address made here is of.
    static func card(of url: URL) -> Int? {
        url.scheme == card ? Int(url.absoluteString.dropFirst(card.count + 1)) : nil
    }

    private func color(_ paint: Paint) -> Color { paint.color(scheme) }

    /// `trims` drops the space after a list item's marker.
    func words(
        _ pieces: [Markup.Piece], trims: Bool = false, in face: Typeface = .reading
    ) -> AttributedString {
        var out = AttributedString()
        for (at, piece) in pieces.enumerated() {
            var text = markup.text(piece.at)
            if trims, at == 0 { text = String(text.drop { $0 == " " }) }
            if piece.look.voice == .blank { text = " " }
            // The marks around code and struck words are seen by how those
            // look.
            if piece.look.voice == .ticks || text == "~~" { continue }
            var part = AttributedString(held(text))
            part.font = font(face, piece.look)
            if piece.look.struck { part.strikethroughStyle = .single }
            switch piece.look.voice {
            case .words, .heading: part = naming(part, in: text)
            case .link:
                part.underlineStyle = .single
                part.foregroundColor = color(.markLink)
                part.link = address(after: at, in: pieces)
            case .code:
                part.font = measures.mono(face, share: Fixed.codeShare)
                part.backgroundColor = color(.panel)
            case .marker, .mark, .address: part.foregroundColor = color(.muted)
            case .blank, .ticks: break
            }
            out += part
        }
        return out
    }

    /// The sans has no italic here, so a table's words stand upright.
    private func font(_ face: Typeface, _ look: Markup.Look) -> Font {
        let font = look.bold ? measures.strong(face) : measures.font(face)
        return look.italic && face.isSerif ? font.italic() : font
    }

    /// Where the link that `at` is of points, if Safari can open it: to the
    /// address right after its words, or to its words, if they're that.
    /// Never to one further on, which is another link's.
    private func address(after at: Int, in pieces: [Markup.Piece]) -> URL? {
        let rest = pieces[at...].drop { [.link, .code, .ticks, .mark].contains($0.look.voice) }
        let isApart = rest.first?.look.voice == .blank
        let next = isApart ? rest.dropFirst().first : nil
        let its = next?.look.voice == .address ? next : nil
        let words = its.map { String(markup.text($0.at).dropFirst().dropLast()) }
        let url = URL(string: words ?? markup.text(pieces[at].at))
        return ["https", "http"].contains(url?.scheme?.lowercased() ?? "") ? url : nil
    }

    /// The cards it names open.
    private func naming(_ part: AttributedString, in text: String) -> AttributedString {
        guard text.contains("#") else { return part }
        var part = part
        for found in held(text).matches(of: /(?:^|[^\w&\/])(#([0-9]+))\b/) {
            guard let number = Int(found.2), cards.contains(number),
                let range = part.range(of: found.1, from: found.range)
            else { continue }
            part[range].link = URL(string: "\(Self.card):\(number)")
            part[range].underlineStyle = .single
            part[range].foregroundColor = color(.markLink)
        }
        return part
    }
}

extension AttributedString {
    /// Where `found` stands, which was found at `at` of the same text.
    fileprivate func range(
        of found: Substring, from at: Range<String.Index>
    ) -> Range<AttributedString.Index>? {
        let from = AttributedString.Index(at.lowerBound, within: self)
        return from.flatMap { self[$0...].range(of: String(found)) }
    }
}

/// Asks before an address in it is opened, with the whole address, by what
/// was tapped (docs/spec-ios.md §8.6).
private struct AsksToOpen: ViewModifier {
    @State private var asked: URL?
    @Environment(\.openURL) private var openURL

    func body(content: Content) -> some View {
        content
            .environment(
                \.openURL,
                OpenURLAction { url in
                    if Ink.card(of: url) == nil { asked = url } else { openURL(url) }
                    return .handled
                }
            )
            .confirmationDialog(
                Text(verbatim: "Open \(asked?.absoluteString ?? "")?"),
                isPresented: Binding(get: { asked != nil }, set: { if !$0 { asked = nil } }),
                titleVisibility: .visible, presenting: asked
            ) { url in
                Button("Open in Safari") { openURL(url) }
                Button("Cancel", role: .cancel) {}
            }
    }
}

// MARK: Code

/// A code block: colored where its language is known, wrapped, and cut after
/// 40 lines until all of it is asked for.
struct CodeBlock: View {
    let markup: Markup
    let fence: Markup.Fence
    /// Whether more of it comes.
    let hasCaret: Bool

    @State private var isWhole = false
    @Environment(\.measures) private var measures
    @Environment(\.colorScheme) private var scheme

    nonisolated static let most = 40

    var body: some View {
        // The line that's about to come isn't there yet.
        let count = fence.code.count - (hasCaret && fence.code.last?.isEmpty == true ? 1 : 0)
        let lines = colored(isWhole ? count : min(count, Self.most))
        let language = markup.text(fence.language)
        let hang = measures.footnote.size * Fixed.codeHang
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: 0) {
                if !language.isEmpty {
                    Text(verbatim: language)
                        .type(.footnote)
                        .foregroundStyle(Paint.muted)
                        .padding(.bottom, Space.xs)
                }
                ForEach(Array(lines.enumerated()), id: \.offset) { at, line in
                    let isLast = hasCaret && at == lines.count - 1
                    (isLast ? Text(line).withCaret(measures.footnote.size) : Text(line))
                        .textRenderer(Hanging(by: hang))
                        .padding(.trailing, hang)
                        .accessibilityRepresentation { Text(line) }
                }
                .type(.footnote)
                .foregroundStyle(Paint.text)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.vertical, Space.m)
            .padding(.horizontal, Space.l)
            .background(Paint.panel, in: .rect(cornerRadius: Corner.box))
            .accessibilityElement(children: .combine)
            .contextMenu { CopyButton(words: whole) }
            if count > lines.count {
                Button {
                    isWhole = true
                } label: {
                    ShowAll(words: "Show all \(count) lines")
                }
                .buttonStyle(.plain)
            }
        }
    }

    private var whole: String {
        fence.code.map(markup.text).joined(separator: "\n")
    }

    /// A string or a comment may go on over lines, so they're read in order.
    private func colored(_ count: Int) -> [AttributedString] {
        var syntax = Syntax(markup.text(fence.language))
        return fence.code.prefix(count).map { at in
            let line = Array(markup.text(at).utf8)
            var out = AttributedString()
            for stretch in syntax.line(markup.text(at)) {
                var part = AttributedString(String(decoding: line[stretch.at], as: UTF8.self))
                part.foregroundColor = Paint(stretch.part).color(scheme)
                out += part
            }
            // A line with nothing on it is as high as the others.
            if out.characters.isEmpty { out = AttributedString(" ") }
            out.font = measures.mono(.footnote)
            return out
        }
    }
}

extension Paint {
    fileprivate init(_ part: Syntax.Part) {
        self =
            switch part {
            case .plain: .text
            case .keyword: .codeKeyword
            case .type, .name: .codeName
            case .text: .codeString
            case .number: .codeNumber
            case .comment: .muted
            case .added: .good
            case .removed: .bad
            }
    }
}

/// Sets the lines a line of code wraps to in, after its first.
private struct Hanging: TextRenderer {
    let by: CGFloat

    func draw(layout: Text.Layout, in context: inout GraphicsContext) {
        for (at, line) in layout.enumerated() {
            var context = context
            if at > 0 { context.translateBy(x: by, y: 0) }
            context.draw(line)
        }
    }
}

struct CopyButton: View {
    let words: String

    var body: some View {
        Button("Copy") { copy(words) }
    }
}

/// "Show all 212 lines", under what it's about.
struct ShowAll: View {
    let words: String

    var body: some View {
        Text(verbatim: words)
            .type(.subheadline)
            .foregroundStyle(Paint.muted)
            .frame(maxWidth: .infinity, minHeight: Space.tap, alignment: .leading)
            .contentShape(.rect)
    }
}

// MARK: Tables

/// A cell is one line, unless it's wider than the screen's text. A table
/// wider than that runs to the screen's edge and scrolls by itself.
private struct TableView: View {
    let markup: Markup
    let table: Markup.Table
    let cards: Set<Int>

    @State private var wide: CGFloat = 0
    @Environment(\.measures) private var measures
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        ScrollView(.horizontal) {
            Grid(alignment: .topLeading, horizontalSpacing: Space.l, verticalSpacing: 0) {
                row(table.head)
                Rectangle()
                    .fill(Paint.muted)
                    .frame(height: Space.hair)
                    .padding(.vertical, Space.xs)
                    .gridCellUnsizedAxes(.horizontal)
                    .accessibilityHidden(true)
                ForEach(Array(table.rows.enumerated()), id: \.offset) { _, cells in
                    row(cells)
                }
            }
            .padding(.horizontal, Space.margin)
        }
        .scrollIndicators(.never)
        .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
        .padding(.horizontal, -Space.margin)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { wide = $0 }
        .type(.subheadline)
        .foregroundStyle(Paint.text)
        .tint(Paint.markLink)
    }

    private func row(_ cells: [Markup.Cell]) -> some View {
        let ink = Ink(markup: markup, cards: cards, measures: measures, scheme: scheme)
        return GridRow {
            ForEach(Array(table.columns.enumerated()), id: \.offset) { at, align in
                Narrowed(width: max(wide - Space.margin - Space.margin, 0)) {
                    Text(ink.words(at < cells.count ? cells[at] : [], in: .subheadline))
                }
                .modifier(AsksToOpen())
                .padding(.vertical, Fixed.cell)
                .gridColumnAlignment(HorizontalAlignment(align))
            }
        }
        .accessibilityElement(children: .combine)
    }
}

extension HorizontalAlignment {
    fileprivate init(_ align: Markup.Align) {
        self =
            switch align {
            case .left: .leading
            case .center: .center
            case .right: .trailing
            }
    }
}
