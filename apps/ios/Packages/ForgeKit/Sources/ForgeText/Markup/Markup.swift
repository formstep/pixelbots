// A port of the Mac's reader (crates/forge-text/src/markup.rs), so that a
// message reads the same on both (docs/spec-ios.md §8.6). Its fixture,
// crates/forge/tests/phone/markup.json, keeps the two the same: change
// neither alone.

/// What a message marks up, whoever wrote it: headings, quotes, rules, lists,
/// tables, code blocks, and bold, code, links and the like in their words.
/// Anything else, and any mark that doesn't close, is text as written. Each
/// line stays a line. An ask is never read this way.
public struct Markup: Hashable, Sendable {
    /// Whether a message is all there.
    public enum Reply: Sendable {
        case whole
        /// More of it may come: what's open in its last line may still close.
        case writing
    }

    /// What a stretch of a line is there for.
    public enum Voice: String, Sendable {
        case words, heading
        /// Words that point somewhere: their address follows them, unless
        /// they say it.
        case link
        /// Words between backticks, and the backticks on one side of them.
        case code, ticks
        /// A list item's marker.
        case marker
        /// A task's box, a footnote's `[^1]`, or the `~~` around struck
        /// words.
        case mark
        /// Where a link points, its parentheses too.
        case address
        /// One blank column, whatever the message has there.
        case blank
        /// The `![` a picture starts with. It's said, never loaded.
        case picture
        /// A `<br>` in a table's cell.
        case lineBreak = "break"
    }

    public struct Look: Hashable, Sendable {
        public var voice = Voice.words
        public var bold = false
        public var italic = false
        public var struck = false
    }

    /// A stretch of a line, by its bytes in the message.
    public struct Piece: Hashable, Sendable {
        public let at: Range<Int>
        public let look: Look
    }

    /// A line of the message outside tables and code blocks.
    public struct Line: Hashable, Sendable {
        public internal(set) var quote: Quote?
        /// The columns before its first word, in its quote.
        public internal(set) var indent = 0
        /// The columns before the words it wraps to the rows below.
        public internal(set) var hang = 0
        public internal(set) var pieces: [Piece] = []
        public internal(set) var isHeading = false
        public internal(set) var rule: Rule?

        /// Whether its writer left this line empty. One in a quote is too.
        public var isBlank: Bool { pieces.isEmpty && rule == nil }

        public var isItem: Bool { pieces.first?.look.voice == .marker }
    }

    /// A line that's drawn, not written.
    public enum Rule: String, Sendable {
        /// Under a first heading.
        case under
        /// In place of the line.
        case across
    }

    /// The quote a block is in.
    public struct Quote: Hashable, Sendable {
        /// The columns before its first `>`.
        public let indent: Int
        public let levels: Int
    }

    public struct Fence: Hashable, Sendable {
        public internal(set) var quote: Quote?
        /// The columns before the words it's under, in its quote.
        public internal(set) var indent = 0
        /// The list markers its opening line starts with, which stand beside
        /// its first row.
        public internal(set) var prefix: Line?
        /// The language it names; empty if it names none.
        public let language: Range<Int>
        /// Each line of code, without the spaces the opening line has too.
        public let code: [Range<Int>]
        /// Whether its closing line is there.
        public let isClosed: Bool
    }

    public enum Align: String, Sendable {
        case left, center, right
    }

    public typealias Cell = [Piece]

    public struct Table: Hashable, Sendable {
        public internal(set) var quote: Quote?
        public let indent: Int
        /// As many as its longest row has cells.
        public let columns: [Align]
        /// A row with more cells than this has columns with no heading.
        public let head: [Cell]
        public let rows: [[Cell]]
    }

    public enum Block: Hashable, Sendable {
        case line(Line)
        case fence(Fence)
        case table(Table)

        public internal(set) var quote: Quote? {
            get {
                switch self {
                case .line(let line): line.quote
                case .fence(let fence): fence.quote
                case .table(let table): table.quote
                }
            }
            set {
                switch self {
                case .line(var line):
                    line.quote = newValue
                    self = .line(line)
                case .fence(var fence):
                    fence.quote = newValue
                    self = .fence(fence)
                case .table(var table):
                    table.quote = newValue
                    self = .table(table)
                }
            }
        }
    }

    let source: Source
    /// In order: one for each line, table and code block.
    public let blocks: [Block]

    /// Reads `text`, which is `marked` already.
    public init(_ text: String, _ reply: Reply = .whole) {
        source = Source(text)
        var reader = Reader(source: source)
        blocks = reader.read(reply)
    }

    public func text(_ at: Range<Int>) -> String {
        source.text(at)
    }

    /// The columns the blanks at `at` take.
    public func columns(_ at: Range<Int>) -> Int {
        source.indentation(at).columns
    }
}

/// A line this many columns past its list item's words keeps its own spaces:
/// it's set in on purpose, so it's no heading, quote or rule.
private let setIn = 4

/// The list items a line may be in, each set in further than the last.
private struct Items {
    /// The columns before an item's marker and before its words.
    private var items: [(indent: Int, hang: Int)] = []

    struct Place {
        var indent: Int
        /// Whether it's set in on purpose.
        var isSetIn: Bool
    }

    /// Keeps the items a line set in by `indent` is in, and says where it
    /// goes.
    mutating func place(_ indent: Int) -> Place {
        while let last = items.last, last.indent >= indent { items.removeLast() }
        let hang = items.last?.hang
        let isSetIn = indent >= (hang ?? 0) + setIn
        return Place(indent: isSetIn ? indent : hang ?? indent, isSetIn: isSetIn)
    }

    mutating func open(indent: Int, hang: Int) {
        items.append((indent, hang))
    }
}

/// Reads a message's lines, each after the ones above it. What a message
/// asks a bot to do is read with it too, a block at a time, so that no name
/// in code counts as one.
struct Reader {
    /// A block of a quote, which is read whole at its first line.
    private struct Read {
        let block: Markup.Block
        /// How many lines it is.
        let taken: Int
        let isLiteral: Bool
    }

    let source: Source
    /// Where the message's last `-->` ends; 0 if it has none.
    private let comments: Int
    /// The paragraph the line being read is in: where the line after it
    /// starts, and where its last `-->` ends.
    private var paragraph = (end: 0, comments: 0)
    /// Nothing is read before this: a comment goes on to here, or a table
    /// that's kept as written.
    private var writtenTo = 0
    private var items = Items()
    /// What's left of the quote being read.
    private var quoted: ArraySlice<Read> = []
    /// Whether the last block is code in a quote.
    private(set) var isQuotedCode = false
    /// Whether the last block is a table's row as written, or says where an
    /// `[a]` points. With a word before it, it would be neither.
    private(set) var isLiteral = false

    init(source: Source) {
        self.init(source: source, comments: source.lastEnd(of: "-->", in: source.all))
    }

    private init(source: Source, comments: Int) {
        self.source = source
        self.comments = comments
    }

    mutating func read(_ reply: Markup.Reply) -> [Markup.Block] {
        var blocks: [Markup.Block] = []
        var rest = source.lines[...]
        while !rest.isEmpty {
            let (block, taken) = block(rest, reply)
            blocks.append(block)
            rest = rest.dropFirst(taken)
        }
        return blocks
    }

    /// The block the first of `lines` starts, and how many of them it is.
    /// The next call goes on after those.
    mutating func block(
        _ lines: ArraySlice<Range<Int>>, _ reply: Markup.Reply
    ) -> (Markup.Block, Int) {
        if quoted.isEmpty { quoted = quote(lines, reply)[...] }
        guard let next = quoted.popFirst() else {
            isQuotedCode = false
            return unquoted(lines, reply)
        }
        if case .fence = next.block { isQuotedCode = true } else { isQuotedCode = false }
        isLiteral = next.isLiteral
        return (next.block, next.taken)
    }

    /// The blocks of the quote the first of `lines` starts, if it does. Its
    /// words are read as a message's of their own, with their own lists.
    private mutating func quote(
        _ lines: ArraySlice<Range<Int>>, _ reply: Markup.Reply
    ) -> [Read] {
        guard let first = lines.first, first.lowerBound >= writtenTo,
            let (quote, _) = quote(first)
        else { return [] }
        var inner: [Range<Int>] = []
        for line in lines {
            guard let next = self.quote(line), next.quote == quote else { break }
            inner.append(next.words)
        }
        let isAll = inner.count == lines.count
        var reader = Reader(source: source, comments: comments)
        var blocks: [Read] = []
        var rest = inner[...]
        while !rest.isEmpty {
            var (block, taken) = reader.unquoted(rest, isAll ? reply : .whole)
            block.quote = quote
            blocks.append(Read(block: block, taken: taken, isLiteral: reader.isLiteral))
            rest = rest.dropFirst(taken)
        }
        writtenTo = max(writtenTo, reader.writtenTo)
        return blocks
    }

    /// The quote `line` is in, and its words there.
    private mutating func quote(
        _ line: Range<Int>
    ) -> (quote: Markup.Quote, words: Range<Int>)? {
        let (blanks, columns) = source.indentation(line)
        let words = line.lowerBound + blanks..<line.upperBound
        // Only a quote is placed here: a blank line leaves its list open.
        guard let (levels, marks) = source.quotes(words) else { return nil }
        let place = items.place(columns)
        guard !place.isSetIn else { return nil }
        let quote = Markup.Quote(indent: place.indent, levels: levels)
        return (quote, words.lowerBound + marks..<words.upperBound)
    }

    /// The same of lines that no quote's marks are read in.
    private mutating func unquoted(
        _ lines: ArraySlice<Range<Int>>, _ reply: Markup.Reply
    ) -> (Markup.Block, Int) {
        let at = lines[lines.startIndex]
        isLiteral = false
        if at.lowerBound >= writtenTo {
            let opening = afterLists(at)
            if let (read, taken) = source.fence(lines, opening: opening) {
                var fence = read
                place(&fence, at, opening: opening.lowerBound)
                return (.fence(fence), taken)
            }
            if let (table, taken) = table(lines, reply) { return (.table(table), taken) }
        }
        if at.lowerBound >= paragraph.end { paragraph = readParagraph(lines) }
        let end = reply == .writing && lines.count == 1 ? End.open : .ended
        return (.line(at.lowerBound < writtenTo ? writtenThenRead(at, end) : words(at, end)), 1)
    }

    /// Puts code under its item's words. Markers on its opening line open
    /// their items, and stay to be drawn beside it.
    private mutating func place(_ fence: inout Markup.Fence, _ at: Range<Int>, opening: Int) {
        let (blanks, columns) = source.indentation(at)
        let place = items.place(columns)
        var prefix = Markup.Line(indent: place.indent)
        var from = at.lowerBound + blanks
        var column = place.indent
        while from < opening, let marker = marker(from..<at.upperBound) {
            let (spaces, wide) = source.indentation(from + marker..<opening)
            let end = from + marker + spaces
            prefix.pieces.append(
                Markup.Piece(at: from..<from + marker, look: Markup.Look(voice: .marker)))
            prefix.pieces.append(Markup.Piece(at: from + marker..<end, look: Markup.Look()))
            let hang = column + marker + wide
            items.open(indent: column, hang: hang)
            (from, column) = (end, hang)
        }
        fence.indent = column
        if !prefix.pieces.isEmpty {
            prefix.hang = column
            fence.prefix = prefix
        }
    }

    private mutating func table(
        _ lines: ArraySlice<Range<Int>>, _ reply: Markup.Reply
    ) -> (Markup.Table, Int)? {
        let first = lines[lines.startIndex]
        guard source.isRow(first) else { return nil }
        let place = items.place(source.indentation(first).columns)
        guard !place.isSetIn else { return nil }
        // The line being written isn't a row until it ends.
        let ended = reply == .whole ? lines : lines.dropLast()
        guard let (rows, taken) = source.table(ended, indent: place.indent) else { return nil }
        guard let rows else {
            isLiteral = true
            writtenTo = lines[lines.startIndex + taken - 1].upperBound
            return nil
        }
        return (rows, taken)
    }

    /// Lines that go on from one another: up to a blank one, or one that
    /// starts a block of its own.
    private func readParagraph(_ lines: ArraySlice<Range<Int>>) -> (end: Int, comments: Int) {
        let first = lines[lines.startIndex]
        let words = source.trimmedStart(first)
        let isAlone = heading(words) != nil || source.footnote(words) != nil
        let more = isAlone ? [] : lines.dropFirst().prefix { !startsBlock($0) }
        let last = more.last ?? first
        return (
            last.upperBound + 1,
            source.lastEnd(of: "-->", in: first.lowerBound..<last.upperBound)
        )
    }

    /// Whether a line can't go on from the line above it.
    private func startsBlock(_ line: Range<Int>) -> Bool {
        let words = source.trimmed(line)
        return words.isEmpty || source.fenceMarks(words) != nil || source.quotes(words) != nil
            || heading(words) != nil || source.footnote(words) != nil || marker(words) != nil
            || isRule(words) || source.isRow(words)
    }

    /// A line that starts where nothing is read: what's left of it after
    /// that is read for marks.
    private mutating func writtenThenRead(_ at: Range<Int>, _ end: End) -> Markup.Line {
        let (blanks, columns) = source.indentation(at)
        let place = items.place(columns)
        let words = at.lowerBound + blanks..<at.upperBound
        let from = min(max(writtenTo, words.lowerBound), words.upperBound)
        var line = written(words.lowerBound..<from, place.indent)
        if from < words.upperBound {
            inline(from..<words.upperBound, Markup.Look(), end, &line.pieces)
        }
        return line
    }

    /// The line at `at`: a rule, a heading, a list item or plain words.
    private mutating func words(_ at: Range<Int>, _ end: End) -> Markup.Line {
        let (blanks, columns) = source.indentation(at)
        let at = at.lowerBound + blanks..<at.upperBound
        guard !at.isEmpty else { return Markup.Line() }
        let place = items.place(columns)
        var line = Markup.Line(indent: place.indent, hang: place.indent)
        if !place.isSetIn, end == .ended, isRule(at) {
            line.rule = .across
            return line
        }
        if !place.isSetIn, let level = heading(at) {
            let title = source.trimmed(at.lowerBound + level..<at.upperBound)
            let look = Markup.Look(voice: .heading, bold: true, italic: level > 2)
            line.isHeading = true
            line.rule = level == 1 && end == .ended ? .under : nil
            inline(title, look, end, &line.pieces)
            return line
        }
        if let marker = marker(at) {
            let line = item(at, columns, marker, end)
            items.open(indent: columns, hang: line.hang)
            return line
        }
        // A table's columns line up only as it's written.
        if source.starts(at, with: "|") {
            isLiteral = true
            return written(at, place.indent)
        }
        isLiteral = source.definition(at) != nil
        inline(at, Markup.Look(), end, &line.pieces)
        return line
    }

    /// The list item at `at`, whose marker is `marker` long: its words hang
    /// after that, and after its box if it's a task.
    private mutating func item(
        _ at: Range<Int>, _ indent: Int, _ marker: Int, _ end: End
    ) -> Markup.Line {
        let start = at.lowerBound
        var pieces = [
            Markup.Piece(at: start..<start + marker, look: Markup.Look(voice: .marker))
        ]
        var from = start + marker
        if let task = task(from..<at.upperBound) {
            pieces.append(Markup.Piece(at: from..<task.lowerBound, look: Markup.Look()))
            pieces.append(Markup.Piece(at: task, look: Markup.Look(voice: .mark)))
            from = task.upperBound
        }
        let spaces = source.count(from..<at.upperBound) { $0 == Ascii.space }
        inline(from..<at.upperBound, Markup.Look(), end, &pieces)
        return Markup.Line(indent: indent, hang: indent + from - start + spaces, pieces: pieces)
    }

    /// Adds the pieces of the words at `at`, and remembers a comment that
    /// goes on below them.
    private mutating func inline(
        _ at: Range<Int>, _ look: Markup.Look, _ end: End, _ pieces: inout [Markup.Piece]
    ) {
        var line = at.lowerBound
        while line > 0, source.bytes[line - 1] != Ascii.newline { line -= 1 }
        // A comment that starts its line may go on over anything; another
        // ends in its paragraph, or a `<!--` would pair with any arrow.
        let startsLine = source.isBlank(line..<at.lowerBound)
        let words = Words(
            source: source, at: at, look: look, end: end, scope: .line,
            comments: paragraph.comments,
            firstComment: startsLine ? comments : paragraph.comments)
        writtenTo = max(writtenTo, words.read(&pieces))
    }

    /// A line of the one stretch `at`, nothing read in it.
    private func written(_ at: Range<Int>, _ indent: Int) -> Markup.Line {
        guard !at.isEmpty else { return Markup.Line() }
        return Markup.Line(
            indent: indent, hang: indent, pieces: [Markup.Piece(at: at, look: Markup.Look())])
    }

    // MARK: What a line starts with

    /// Whether `words` are a rule and nothing else.
    private func isRule(_ words: Range<Int>) -> Bool {
        let words = source.trimmedEnd(words)
        let isDashes = words.count >= 3 && source.bytes[words].allSatisfy { $0 == UInt8(ascii: "-") }
        return isDashes || ["***", "___"].contains { words.count == 3 && source.starts(words, with: $0) }
    }

    /// How many `#`s `words` start with, if they make a heading of the words
    /// after them.
    private func heading(_ words: Range<Int>) -> Int? {
        guard let level = source.headingMarks(words) else { return nil }
        return source.isBlank(words.lowerBound + level..<words.upperBound) ? nil : level
    }

    /// What follows the list markers a line starts with: code may open there.
    private func afterLists(_ line: Range<Int>) -> Range<Int> {
        var words = line
        while true {
            words = words.lowerBound + source.indentation(words).blanks..<words.upperBound
            guard let length = marker(words) else { return words }
            words = words.lowerBound + length..<words.upperBound
        }
    }

    /// The length of the list marker `words` starts with, if a space and
    /// then words follow it.
    private func marker(_ words: Range<Int>) -> Int? {
        guard let mark = source.itemMark(words) else { return nil }
        return source.isBlank(words.lowerBound + mark..<words.upperBound) ? nil : mark
    }

    /// Where a task's box is in what follows a list item's marker, if a
    /// space and then words follow one.
    private func task(_ item: Range<Int>) -> Range<Int>? {
        let start = item.lowerBound + source.count(item) { $0 == Ascii.space }
        let rest = start..<item.upperBound
        guard ["[ ] ", "[x] ", "[X] "].contains(where: { source.starts(rest, with: $0) }),
            !source.isBlank(start + 3..<item.upperBound)
        else { return nil }
        return start..<start + 3
    }
}

extension Source {
    /// The quote `words` start with: its levels, and the bytes of its `>`s
    /// and the spaces after them.
    func quotes(_ words: Range<Int>) -> (levels: Int, marks: Int)? {
        var (levels, at) = (0, words.lowerBound)
        while true {
            let (blanks, columns) = indentation(at..<words.upperBound)
            let mark = at + blanks
            guard byte(mark, before: words.upperBound) == UInt8(ascii: ">") else { break }
            let next = byte(mark + 1, before: words.upperBound)
            let hasSpace = next == Ascii.space
            guard columns < setIn, hasSpace || next == nil || next == UInt8(ascii: ">") else {
                break
            }
            levels += 1
            at = mark + (hasSpace ? 2 : 1)
        }
        return levels > 0 ? (levels, at - words.lowerBound) : nil
    }

    /// The length of the list marker `words` starts with, if a space follows
    /// it.
    func itemMark(_ words: Range<Int>) -> Int? {
        let digits = count(words, while: Ascii.isDigit)
        guard let mark = byte(words.lowerBound + digits, before: words.upperBound),
            digits <= 9, (digits == 0 ? "-*+" : ".)").utf8.contains(mark)
        else { return nil }
        let after = words.lowerBound + digits + 1..<words.upperBound
        return starts(after, with: " ") ? digits + 1 : nil
    }

    /// How many `#`s `words` start with before a space. They make a heading
    /// once a title follows them.
    func headingMarks(_ words: Range<Int>) -> Int? {
        let level = count(words) { $0 == UInt8(ascii: "#") }
        let rest = words.lowerBound + level..<words.upperBound
        return (1...6).contains(level) && starts(rest, with: " ") ? level : nil
    }
}
