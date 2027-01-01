import ForgeText
import SwiftUI

// Markdown as the Mac's reader reads it (docs/spec-ios.md §8.6): each line,
// code block and table is a view of its own.

/// Whose words they are, and so what they're set in.
struct MarkdownStyle: Hashable {
    let face: Typeface
    var paint = Paint.text
    /// The ground of code.
    var code = Paint.panel
    /// Whether a code block has its language's colors.
    var isColored = true
    /// The bots whose names stand out.
    var bots: Set<String> = []
    /// Whether its lines are as far apart as a bot's, though it's in Body.
    var hasChatLeading = false
    /// Whether it's on a bubble's ground: its tables stay within that.
    var isInBubble = false
    /// Whether it stands in your bubble, where a long press opens the menu:
    /// then none of its words can be selected.
    var hasMenu = false

    /// A bot's, or a project's instructions.
    static let read = MarkdownStyle(face: .reading)
    /// A bot's, in its bubble on a phone.
    static let inBubble = MarkdownStyle(face: .reading, code: .raised, isInBubble: true)
    /// What a bot is for, beside its face.
    static let muted = MarkdownStyle(face: .subheadline, paint: .muted)

    /// A note or a meaning in the Mac app.
    static let desk = MarkdownStyle(face: .body)
    static let deskMuted = MarkdownStyle(face: .body, paint: .muted)

    /// `code` is the ground of code in it: another than the bubble's.
    static func yours(naming bots: Set<String>, hasMenu: Bool, code: Paint = .raised) -> MarkdownStyle {
        MarkdownStyle(
            face: .body, code: code, isColored: false, bots: bots, hasChatLeading: true,
            isInBubble: true, hasMenu: hasMenu)
    }
}

/// A text, whole. It's read anew only when it changes.
struct MarkdownView: View, Equatable {
    let text: String
    /// The cards it may name, which open.
    var cards: Set<Int> = []
    var style = MarkdownStyle.read

    var body: some View {
        let reading = Reading(text)
        MarkdownPiece(
            reading: reading, parts: 0..<reading.parts.count, cards: cards, style: style)
    }
}

/// Some of a reading's parts, one under the other. With the piece before it
/// right over it, it's as if they were one.
struct MarkdownPiece: View, Equatable {
    let reading: Reading
    let parts: Range<Int>
    var cards: Set<Int> = []
    var style = MarkdownStyle.read
    /// Whether it takes all the width it's given.
    var isWide = true
    /// Whether its first part stands at its top, without the room to what's
    /// over it in the text: it begins a bubble of its own.
    var startsTight = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(parts, id: \.self) { at in
                view(part(at), hasCaret: at == reading.caret)
            }
        }
        .hitsLinks()
        .frame(maxWidth: isWide ? .infinity : nil, alignment: .leading)
    }

    private func part(_ at: Int) -> MarkdownPart {
        var part = reading.parts[at]
        if startsTight, at == parts.lowerBound { part.gap = 0 }
        return part
    }

    @ViewBuilder
    private func view(_ part: MarkdownPart, hasCaret: Bool) -> some View {
        let markup = reading.markup
        switch part.block {
        case .line(let line):
            LineView(
                markup: markup, line: line, part: part, cards: cards, style: style,
                hasCaret: hasCaret)
        case .fence(let fence):
            Hung(part: part, style: style) {
                CodeBlock(markup: markup, fence: fence, hasCaret: hasCaret, style: style)
            }
        case .table(let table):
            Hung(part: part, style: style, alignment: .top) {
                TableView(
                    markup: markup, table: table, cards: cards, style: style,
                    runsToEdge: !style.isInBubble && !part.isSetIn)
            }
        }
    }
}

// MARK: Where a block stands

/// A block in its quotes and lists: a line for each quote, and its marker
/// hanging before it. What's under an item keeps its marker's room, so it
/// stands under the item's words at every text size.
private struct Hung<Content: View>: View {
    let part: MarkdownPart
    let style: MarkdownStyle
    var alignment = VerticalAlignment.firstTextBaseline
    @ViewBuilder let content: Content

    var body: some View {
        if part.quotes == 0 {
            row.padding(.top, part.gap)
        } else {
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: 0) {
                    room(part.around)
                    QuoteLines(levels: part.quotesOver)
                }
                .frame(height: part.gap)
                HStack(alignment: alignment, spacing: 0) {
                    room(part.around)
                    row
                        .padding(
                            .leading, CGFloat(part.quotes) * (QuoteLines.width + Space.m))
                        .overlay(alignment: .leading) { QuoteLines(levels: part.quotes) }
                }
            }
            .set(in: style)
        }
    }

    private var row: some View {
        HStack(alignment: alignment, spacing: 0) {
            room(part.under)
            ForEach(Array(part.own.enumerated()), id: \.offset) { _, marker in
                column(marker)
                    .accessibilityLabel(Text(verbatim: marker.spoken ?? ""))
                    .accessibilityHidden(marker.spoken == nil)
            }
            content
        }
        .set(in: style)
    }

    private func room(_ markers: [Marker]) -> some View {
        ForEach(Array(markers.enumerated()), id: \.offset) { _, marker in
            if case .deeper = marker { column(marker) } else { column(marker).hidden() }
        }
    }

    private func column(_ marker: Marker) -> some View {
        Text(verbatim: marker.drawn)
            .foregroundStyle(Paint.muted)
            .fixedSize()
            .padding(.trailing, marker.isTask ? Space.s : 0)
            .frame(minWidth: marker.isDeeper ? 0 : Space.xl, alignment: .leading)
    }
}

extension Marker {
    fileprivate var isTask: Bool {
        if case .task = self { true } else { false }
    }

    fileprivate var isDeeper: Bool {
        if case .deeper = self { true } else { false }
    }
}

/// A line for each quote, as high as what stands in it.
private struct QuoteLines: View {
    let levels: Int

    static let width = 2 * Space.hair

    var body: some View {
        HStack(spacing: Space.m) {
            ForEach(0..<levels, id: \.self) { _ in
                Rectangle().fill(Paint.muted).frame(width: Self.width)
            }
        }
        .accessibilityHidden(true)
    }
}

extension View {
    @ViewBuilder
    fileprivate func set(in style: MarkdownStyle) -> some View {
        if style.hasChatLeading { reads() } else { type(style.face) }
    }

    /// A heading that a text has itself. It's under Forge's own, whatever it
    /// says: level 1 is never a writer's to take.
    fileprivate func heading(_ isHeading: Bool) -> some View {
        accessibilityAddTraits(isHeading ? .isHeader : [])
            .accessibilityHeading(isHeading ? .h2 : .unspecified)
    }
}

// MARK: A line

private struct LineView: View {
    let markup: Markup
    let line: Markup.Line
    let part: MarkdownPart
    let cards: Set<Int>
    let style: MarkdownStyle
    let hasCaret: Bool

    // Never the whole environment: something in it changes at each turn of
    // the chat, and every line of it would be made anew.
    @Environment(\.measures) private var measures
    @Environment(\.colorScheme) private var scheme
    @Environment(\.messageNames) private var names
    @Environment(\.isDesk) private var isDesk

    @Environment(\.messageLooks) private var looks

    private var marks: MessageMarks {
        MessageMarks(names: names, looks: looks, measures: measures, face: style.face, scheme: scheme)
    }

    var body: some View {
        let ink = Ink(
            markup: markup, cards: cards, measures: measures, scheme: scheme, style: style, names: names)
        let words = ink.words(of: line)
        // A question on every line would cost a long chat more than its words.
        if words.runs.contains(where: { $0.link != nil }) {
            hung(words).modifier(AsksToOpen(addresses: words.addresses))
        } else {
            hung(words)
        }
    }

    private func hung(_ words: AttributedString) -> some View {
        Hung(part: part, style: style) {
            if line.rule == .across {
                Rectangle()
                    .fill(Paint.muted)
                    .frame(height: Space.hair)
                    .accessibilityHidden(true)
            } else if hasCaret {
                // What's still being written can't be selected: the caret
                // would be copied, and heard, with it.
                Text(tapping: words, marks: marks).withCaret(measures.scale(style.face).size)
                    .foregroundStyle(style.paint)
                    .accessibilityRepresentation { Text(words) }
            } else {
                still(words)
            }
        }
        .tint(Paint.markLink)
        .accessibilityElement(children: .combine)
        .heading(line.isHeading)
    }

    @ViewBuilder
    private func still(_ words: AttributedString) -> some View {
        let text = Text(tapping: words, marks: marks).foregroundStyle(style.paint)
        if style.hasMenu {
            text.reached(words, isDesk: isDesk)
        } else {
            text.textSelection(.enabled).reached(words, isDesk: isDesk)
        }
    }
}

// MARK: The caret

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

// MARK: Code

/// A code block: colored where its language is known, wrapped, and cut after
/// 40 lines until all of it is asked for.
struct CodeBlock: View {
    let markup: Markup
    let fence: Markup.Fence
    /// Whether more of it comes.
    let hasCaret: Bool
    var style = MarkdownStyle.read

    @State private var isWhole = false
    @Environment(\.measures) private var measures
    @Environment(\.colorScheme) private var scheme
    @Environment(\.messageNames) private var names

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
            .background(style.code, in: .rect(cornerRadius: Corner.box))
            .accessibilityElement(children: .combine)
            .contextMenu { CopyButton(words: whole) }
            if count > lines.count {
                Button {
                    isWhole = true
                } label: {
                    ShowAll(words: "Show all \(count) lines")
                }
                .buttonStyle(.plain)
                .hovered()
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
                let paint = style.isColored ? Paint(stretch.part) : .text
                part.foregroundColor = paint.color(scheme)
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
struct Hanging: TextRenderer {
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

/// A cell is one line, unless it's wider than the text around the table. A
/// table wider than that scrolls by itself, and runs to the screen's edge
/// where it stands in nothing.
private struct TableView: View {
    let markup: Markup
    let table: Markup.Table
    let cards: Set<Int>
    let style: MarkdownStyle
    let runsToEdge: Bool

    @State private var wide: CGFloat = 0
    @Environment(\.measures) private var measures
    @Environment(\.colorScheme) private var scheme
    @Environment(\.messageNames) private var names

    @Environment(\.messageLooks) private var looks

    private var marks: MessageMarks {
        MessageMarks(names: names, looks: looks, measures: measures, face: .subheadline, scheme: scheme)
    }

    var body: some View {
        ScrollView(.horizontal) {
            Grid(alignment: .topLeading, horizontalSpacing: Space.l, verticalSpacing: 0) {
                row(table.head, isHead: true)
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
            .padding(.horizontal, side)
        }
        .scrollIndicators(.never)
        .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
        .padding(.horizontal, -side)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { wide = $0 }
        .type(.subheadline)
        .foregroundStyle(Paint.text)
        .tint(Paint.markLink)
    }

    private var side: CGFloat { runsToEdge ? Space.margin : 0 }

    private func row(_ cells: [Markup.Cell], isHead: Bool = false) -> some View {
        let ink = Ink(
            markup: markup, cards: cards, measures: measures, scheme: scheme, style: style, names: names)
        return GridRow {
            ForEach(Array(table.columns.enumerated()), id: \.offset) { at, align in
                let words = ink.words(at < cells.count ? cells[at] : [], in: .subheadline)
                let head = !isHead && at < table.head.count
                    ? ink.spoken(ink.words(table.head[at], in: .subheadline)) : ""
                cell(words, spoken: (head.isEmpty ? "" : "\(head): ") + ink.spoken(words))
                    .heading(isHead)
                    .padding(.vertical, Fixed.cell)
                    .gridColumnAlignment(HorizontalAlignment(align))
            }
        }
    }

    /// It's heard with its column's name, in the order of its row.
    @ViewBuilder
    private func cell(_ words: AttributedString, spoken: String) -> some View {
        let cell = Narrowed(width: wide) {
            Text(tapping: words, marks: marks).fixedSize(horizontal: false, vertical: true)
        }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(verbatim: spoken))
            .accessibilityHidden(words.characters.isEmpty)
        if words.runs.contains(where: { $0.link != nil }) {
            cell.modifier(AsksToOpen(addresses: words.addresses))
        } else {
            cell
        }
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
