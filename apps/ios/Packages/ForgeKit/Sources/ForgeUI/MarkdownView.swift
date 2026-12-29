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
    /// Whether it stands in your bubble, which has a menu of its own.
    var isYours = false

    /// A bot's, or a project's instructions.
    static let read = MarkdownStyle(face: .reading)
    /// What a bot is for, beside its face.
    static let muted = MarkdownStyle(face: .subheadline, paint: .muted)

    static func yours(naming bots: Set<String>) -> MarkdownStyle {
        MarkdownStyle(face: .body, code: .raised, isColored: false, bots: bots, isYours: true)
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

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(parts, id: \.self) { at in
                view(reading.parts[at], hasCaret: at == reading.caret)
            }
        }
        .frame(maxWidth: isWide ? .infinity : nil, alignment: .leading)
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
                    runsToEdge: !style.isYours && !part.isSetIn)
            }
        }
    }
}

extension Markup.Block {
    var isEmptyFence: Bool {
        if case .fence(let fence) = self { fence.code.allSatisfy(\.isEmpty) } else { false }
    }
}

/// What hangs before a list item's words.
enum Marker: Hashable {
    case bullet
    /// As it's written, with its stop.
    case number(String)
    case task(isDone: Bool)
    /// The `>`s of a quote deeper than there are lines for.
    case deeper(Int)

    var drawn: String {
        switch self {
        case .bullet: "•"
        case .number(let written): "\(written) "
        case .task(let isDone): isDone ? "☑" : "☐"
        case .deeper(let levels): String(repeating: "> ", count: levels)
        }
    }

    /// A bullet says nothing, so it isn't heard. A number is.
    var spoken: String? {
        switch self {
        case .bullet: nil
        case .number, .deeper: drawn
        case .task(let isDone): isDone ? "completed" : "not completed"
        }
    }

    fileprivate init(_ written: String) {
        self = ["-", "*", "+"].contains(written) ? .bullet : .number(written)
    }
}

/// A block, with where it stands: in which lists and quotes, and how far
/// from the block over it.
struct MarkdownPart: Hashable {
    let block: Markup.Block
    var gap: CGFloat = 0
    /// How many quotes it's drawn in, and how many of their lines go on
    /// through the gap over it.
    var quotes = 0
    var quotesOver = 0
    /// The markers of the items its quote is in, whose room it keeps.
    var around: [Marker] = []
    /// Those of the items it's in itself, and then its own.
    var under: [Marker] = []
    var own: [Marker] = []

    static let mostQuotes = 3
    /// How many items' room is kept: a list set in further has no room left
    /// for its words.
    fileprivate static let mostItems = 8

    var isSetIn: Bool { quotes > 0 || !under.isEmpty || !own.isEmpty }

    /// The blank lines between blocks are room, not blocks.
    static func all(of markup: Markup) -> [MarkdownPart] {
        var parts: [MarkdownPart] = []
        var (items, quoted) = (OpenItems(), OpenItems())
        var quote: Markup.Quote?
        var (wasBlank, quotesOver) = (false, 0)
        for block in markup.blocks {
            var part = MarkdownPart(block: block)
            let levels = block.quote?.levels ?? 0
            part.quotes = min(levels, mostQuotes)
            // The quote's list, if it's another quote, is another list.
            let isSameQuote = block.quote == quote
            if !isSameQuote { quoted = OpenItems() }
            quotesOver = block.quote?.indent == quote?.indent ? min(quotesOver, part.quotes) : 0
            quote = block.quote
            if case .line(let line) = block, line.isBlank {
                wasBlank = true
                continue
            }
            if let its = block.quote {
                part.around = items.around(its.indent)
                (part.under, part.own) = quoted.take(block, in: markup)
                if levels > mostQuotes { part.under.insert(.deeper(levels - mostQuotes), at: 0) }
            } else {
                (part.under, part.own) = items.take(block, in: markup)
            }
            if let before = parts.last {
                part.gap = wasBlank ? Space.m : part.gap(after: before, isSameQuote: isSameQuote)
                part.quotesOver = quotesOver
            }
            (wasBlank, quotesOver) = (false, part.quotes)
            parts.append(part)
        }
        return parts
    }

    private func gap(after before: MarkdownPart, isSameQuote: Bool) -> CGFloat {
        if !isSameQuote || before.isApart || isApart { return Space.m }
        let isList = !before.under.isEmpty || !before.own.isEmpty
        guard let marker = own.last else { return isList && under.isEmpty ? Space.m : 0 }
        if case .task = marker { return Space.m }
        return isList ? Space.s : Space.m
    }

    /// Code, a table, a heading and a rule always stand apart.
    private var isApart: Bool {
        if case .line(let line) = block { line.isHeading || line.rule != nil } else { true }
    }
}

/// The list items that a line may go on in.
private struct OpenItems {
    private var items: [(hang: Int, marker: Marker)] = []

    /// The markers of the items that what's set in by `indent` is in. A
    /// marker's own column says that; a line that goes on stands under its
    /// item's words.
    mutating func around(_ indent: Int) -> [Marker] {
        while let last = items.last, last.hang > indent { items.removeLast() }
        return items.prefix(MarkdownPart.mostItems).map(\.marker)
    }

    /// The markers `block` is under, and its own, whose items it opens.
    mutating func take(
        _ block: Markup.Block, in markup: Markup
    ) -> (under: [Marker], own: [Marker]) {
        switch block {
        case .table(let table): return (around(table.indent), [])
        case .line(let line):
            let under = around(line.indent)
            guard let marker = line.marker(in: markup) else { return (under, []) }
            items.append((line.hang, marker))
            return (under, [marker])
        case .fence(let fence):
            guard let prefix = fence.prefix else { return (around(fence.indent), []) }
            let under = around(prefix.indent)
            var (hang, own) = (prefix.indent, [Marker]())
            // Each marker, and then the spaces after it.
            for piece in prefix.pieces {
                hang += piece.at.count
                if piece.look.voice == .marker {
                    own.append(Marker(markup.text(piece.at)))
                } else if let last = own.last {
                    items.append((hang, last))
                }
            }
            return (under, own)
        }
    }
}

extension Markup.Line {
    fileprivate func marker(in markup: Markup) -> Marker? {
        guard isItem, let first = pieces.first else { return nil }
        if let isDone = isDone(in: markup) { return .task(isDone: isDone) }
        return Marker(markup.text(first.at))
    }

    /// Whether the task it is was done. None if it's no task.
    private func isDone(in markup: Markup) -> Bool? {
        guard pieces.count > 2, pieces[2].look.voice == .mark else { return nil }
        return switch markup.text(pieces[2].at) {
        case "[ ]": false
        case "[x]", "[X]": true
        default: nil
        }
    }

    /// Its words, without the marker that hangs before them.
    fileprivate func words(in markup: Markup) -> ArraySlice<Markup.Piece> {
        isItem ? pieces.dropFirst(isDone(in: markup) == nil ? 1 : 3) : pieces[...]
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
        if style.isYours { reads() } else { type(style.face) }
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

    var body: some View {
        let ink = Ink(
            markup: markup, cards: cards, measures: measures, scheme: scheme, style: style)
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
                Text(words).withCaret(measures.scale(style.face).size)
                    .foregroundStyle(style.paint)
                    .accessibilityRepresentation { Text(words) }
            } else {
                still(words)
            }
        }
        .tint(Paint.markLink)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(line.isHeading ? .isHeader : [])
    }

    /// In your bubble a long press opens its menu, so nothing is selected.
    @ViewBuilder
    private func still(_ words: AttributedString) -> some View {
        let text = Text(tapping: words).foregroundStyle(style.paint)
        let isBare = words.runs.contains { $0[Bare.self] != nil }
        if style.isYours {
            text.reached(isBare)
        } else {
            text.textSelection(.enabled).reached(isBare)
        }
    }
}

// MARK: A bare address

/// On an address that stands for itself, which is to be hit like a button.
private enum Bare: AttributedStringKey {
    typealias Value = URL
    static let name = "forge.bare"
}

/// The same, where the text is laid out.
private struct BareMark: TextAttribute {
    let url: URL
}

extension AttributedString {
    /// The addresses it opens, in order.
    fileprivate var addresses: [URL] {
        runs.compactMap(\.link).filter { Ink.card(of: $0) == nil }
            .reduce(into: []) { if !$0.contains($1) { $0.append($1) } }
    }
}

extension Text {
    /// `words`, with each bare address marked where it's laid out.
    init(tapping words: AttributedString) {
        guard words.runs.contains(where: { $0[Bare.self] != nil }) else {
            self.init(words)
            return
        }
        self = words.runs[Bare.self].reduce(Text(verbatim: "")) { line, run in
            let (url, range) = run
            let part = Text(AttributedString(words[range]))
            return Text("\(line)\(url.map { part.customAttribute(BareMark(url: $0)) } ?? part)")
        }
    }
}

extension View {
    /// Makes a bare address at least as high to hit as a button. The words
    /// themselves are the system's to tap; what's added is over and under
    /// them.
    @ViewBuilder
    func reached(_ isBare: Bool) -> some View {
        if isBare {
            overlayPreferenceValue(Text.LayoutKey.self) { ReachOfAddresses(layouts: $0) }
                .frame(minHeight: Space.tap)
        } else {
            self
        }
    }
}

struct ReachOfAddresses: View {
    let layouts: Text.LayoutKey.Value

    @Environment(\.openURL) private var openURL

    var body: some View {
        GeometryReader { room in
            ForEach(Array(Self.lines(layouts, room).enumerated()), id: \.offset) { _, line in
                let high = max(Space.tap, line.rect.height)
                Color.clear
                    .contentShape(OverAndUnder(middle: line.rect.height))
                    .onTapGesture { openURL(line.url) }
                    .frame(width: max(Space.tap, line.rect.width), height: high)
                    .position(x: line.rect.midX, y: line.rect.midY)
            }
        }
        .accessibilityHidden(true)
    }

    /// Where each line of an address stands.
    static func lines(
        _ layouts: Text.LayoutKey.Value, _ room: GeometryProxy
    ) -> [(url: URL, rect: CGRect)] {
        layouts.flatMap { anchored in
            let origin = room[anchored.origin]
            return anchored.layout.flatMap { line in
                line.compactMap { run in
                    run[BareMark.self].map {
                        ($0.url, run.typographicBounds.rect.offsetBy(dx: origin.x, dy: origin.y))
                    }
                }
            }
        }
    }
}

/// All of an area but its middle.
struct OverAndUnder: Shape {
    let middle: CGFloat

    func path(in rect: CGRect) -> Path {
        let high = max(0, (rect.height - middle) / 2)
        var path = Path(CGRect(x: rect.minX, y: rect.minY, width: rect.width, height: high))
        path.addRect(CGRect(x: rect.minX, y: rect.maxY - high, width: rect.width, height: high))
        return path
    }
}

// MARK: Its words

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
    var style = MarkdownStyle.read

    /// What a tap on a card's number opens, as an address.
    private nonisolated static let card = "forge-card"

    /// The card an address made here is of.
    nonisolated static func card(of url: URL) -> Int? {
        url.scheme == card ? Int(url.absoluteString.dropFirst(card.count + 1)) : nil
    }

    private func color(_ paint: Paint) -> Color { paint.color(scheme) }

    /// A line's, without the marker that hangs before them.
    func words(of line: Markup.Line) -> AttributedString {
        words(Array(line.words(in: markup)), trims: line.isItem)
    }

    /// The same, as they're read aloud.
    func spoken(_ words: AttributedString) -> String {
        String(words.characters).replacing("\u{2060}", with: "")
    }

    /// `trims` drops the space after a list item's marker.
    func words(
        _ pieces: [Markup.Piece], trims: Bool = false, in face: Typeface? = nil
    ) -> AttributedString {
        let face = face ?? style.face
        var out = AttributedString()
        for (at, piece) in pieces.enumerated() {
            var text = markup.text(piece.at)
            if trims, at == 0 { text = String(text.drop { $0 == " " }) }
            switch piece.look.voice {
            case .blank: text = " "
            case .picture: text = "picture "
            case .lineBreak: text = "\n"
            default: break
            }
            // The marks around code and struck words are seen by how those
            // look.
            if piece.look.voice == .ticks || text == "~~" { continue }
            var part = AttributedString(held(text))
            part.font = font(face, piece.look)
            if piece.look.struck { part.strikethroughStyle = .single }
            switch piece.look.voice {
            case .words, .heading: part = naming(part, in: text, face)
            case .link:
                part.underlineStyle = .single
                part.foregroundColor = color(.markLink)
                let (url, isBare) = address(of: at, in: pieces)
                part.link = url
                if isBare { part[Bare.self] = url }
            case .code:
                part.font = measures.mono(face, share: Fixed.codeShare)
                part.backgroundColor = color(style.code)
            case .address where isPictures(at, in: pieces): part = opening(part)
            case .marker, .mark, .address, .picture: part.foregroundColor = color(.muted)
            case .blank, .ticks, .lineBreak: break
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
    /// address right after its words, or to its words, if they're that: then
    /// it's bare. Never to one further on, which is another link's.
    private func address(of at: Int, in pieces: [Markup.Piece]) -> (URL?, isBare: Bool) {
        var rest = pieces[at...].drop { [.link, .code, .ticks, .mark].contains($0.look.voice) }
        // A picture in the link's words has its own address right after them.
        if isPictures(at, in: pieces), let its = rest.firstIndex(where: { $0.look.voice == .address }) {
            rest = rest[(its + 1)...].drop { [.link, .code, .ticks, .mark].contains($0.look.voice) }
        }
        let isApart = rest.first?.look.voice == .blank
        let next = isApart ? rest.dropFirst().first : nil
        let its = next?.look.voice == .address ? next : nil
        let words = its.map { String(markup.text($0.at).dropFirst().dropLast()) }
        return (Self.web(words ?? markup.text(pieces[at].at)), its == nil)
    }

    private static func web(_ address: String) -> URL? {
        let url = URL(string: address)
        return ["https", "http"].contains(url?.scheme?.lowercased() ?? "") ? url : nil
    }

    /// Whether the address at `at` is a picture's: that's where it opens.
    private func isPictures(_ at: Int, in pieces: [Markup.Piece]) -> Bool {
        let before = pieces[..<at].last { [.address, .picture].contains($0.look.voice) }
        return before?.look.voice == .picture
    }

    /// A picture's address, in its parentheses. Nothing is loaded from it.
    private func opening(_ part: AttributedString) -> AttributedString {
        var part = part
        part.foregroundColor = color(.muted)
        guard part.characters.count > 2, let url = Self.web(
            String(part.characters.dropFirst().dropLast()).replacing("\u{2060}", with: ""))
        else { return part }
        let ends = part.characters
        let its = ends.index(after: ends.startIndex)..<ends.index(before: ends.endIndex)
        part[its].link = url
        part[its][Bare.self] = url
        part[its].underlineStyle = .single
        part[its].foregroundColor = color(.markLink)
        return part
    }

    /// The cards it names open, and in your words a bot's name stands out.
    private func naming(
        _ part: AttributedString, in text: String, _ face: Typeface
    ) -> AttributedString {
        var part = part
        if !style.bots.isEmpty {
            for found in held(text).matches(of: /(?:^|[\s(])(@([\w-]+))/)
            where style.bots.contains(String(found.2)) {
                guard let range = part.range(of: found.1, from: found.range) else { continue }
                part[range].font = measures.strong(face)
            }
        }
        guard text.contains("#") else { return part }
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
/// was tapped (docs/spec-ios.md §8.6). VoiceOver says so, and has each
/// address as an action.
struct AsksToOpen: ViewModifier {
    let addresses: [URL]

    static func question(_ url: URL) -> String { "Open \(url.absoluteString)?" }

    @State private var asked: URL?
    @Environment(\.openURL) private var openURL

    func body(content: Content) -> some View {
        content
            .accessibilityHint(Text(verbatim: addresses.isEmpty ? "" : "Asks before opening"))
            .accessibilityActions {
                ForEach(addresses, id: \.self) { url in
                    Button {
                        asked = url
                    } label: {
                        Text(verbatim: "Open \(url.absoluteString)")
                    }
                }
            }
            .environment(
                \.openURL,
                OpenURLAction { url in
                    if Ink.card(of: url) == nil { asked = url } else { openURL(url) }
                    return .handled
                }
            )
            .confirmationDialog(
                Text(verbatim: asked.map(Self.question) ?? ""),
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
    var style = MarkdownStyle.read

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
            markup: markup, cards: cards, measures: measures, scheme: scheme, style: style)
        return GridRow {
            ForEach(Array(table.columns.enumerated()), id: \.offset) { at, align in
                let words = ink.words(at < cells.count ? cells[at] : [], in: .subheadline)
                let head = !isHead && at < table.head.count
                    ? ink.spoken(ink.words(table.head[at], in: .subheadline)) : ""
                cell(words, spoken: (head.isEmpty ? "" : "\(head): ") + ink.spoken(words))
                    .accessibilityAddTraits(isHead ? .isHeader : [])
                    .padding(.vertical, Fixed.cell)
                    .gridColumnAlignment(HorizontalAlignment(align))
            }
        }
    }

    /// It's heard with its column's name, in the order of its row.
    @ViewBuilder
    private func cell(_ words: AttributedString, spoken: String) -> some View {
        let cell = Narrowed(width: max(wide - side - side, 0)) {
            Text(words).fixedSize(horizontal: false, vertical: true)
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
