/// `text` for a page's bot, unless it names someone outside code, be it a
/// name this factory doesn't know: the Mac says so when it's asked what
/// sending starts. It's `composer::to_bot` in Rust, which the Mac reads a
/// message by, and both are held to the same examples.
public func addressed(_ text: String, to bot: String) -> String {
    let source = Source(text)
    var reader = Reader(source: source)
    var lines = source.lines[...]
    let hasAt = source.bytes.contains(UInt8(ascii: "@"))
    while hasAt, let first = lines.first {
        let (block, count) = reader.block(lines, .whole)
        let end = lines[lines.startIndex + count - 1].upperBound
        if !reader.isQuotedCode, !block.isFence,
            source.hasMention(in: first.lowerBound..<end, outside: block)
        {
            return text
        }
        lines = lines.dropFirst(count)
    }
    return leading("@\(bot)", text)
}

/// `words` before `text`, on a line of their own where they'd change what
/// its first line is: they'd make words of a fence or a table, and wake the
/// names in it, or take away the list a quote further down is placed by.
public func leading(_ words: String, _ text: String) -> String {
    let source = Source(text)
    let lines = source.lines
    guard let first = lines.first else { return words + " " }
    var reader = Reader(source: source)
    let (block, _) = reader.block(lines[...], .whole)
    let ownLine = reader.isQuotedCode || reader.isLiteral
        || block.needsOwnLine(source, first, multiple: lines.count > 1)
    return words + (ownLine ? "\n" : " ") + text
}

/// The cards `text` names, in order, as the Mac reads them (spec §6.2): it's
/// `card_spans` in Rust, and both are held to the same examples.
public func cardsNamed(in text: String) -> [Int] {
    let source = Source(text)
    guard source.bytes.contains(UInt8(ascii: "#")) else { return [] }
    var reader = Reader(source: source)
    var lines = source.lines[...]
    // The Mac keeps a generated final line outside even an unclosed fence
    // (forge_text::code::before_page_card).
    var pageCard: Int?
    if let last = source.pageCardLine {
        pageCard = source.card(at: last)
        lines = lines.prefix { $0.upperBound < last }
    }
    var found: [Int] = []
    while let first = lines.first {
        let (block, count) = reader.block(lines, .whole)
        let end = lines[lines.startIndex + count - 1].upperBound
        if !reader.isQuotedCode, !block.isFence {
            found += source.marks("#", in: first.lowerBound..<end, outside: block).compactMap(source.card)
        }
        lines = lines.dropFirst(count)
    }
    if let pageCard { found.append(pageCard) }
    return found
}

private extension Markup.Block {
    func needsOwnLine(_ source: Source, _ first: Range<Int>, multiple: Bool) -> Bool {
        switch self {
        case .fence, .table: return true
        case .line(let line):
            guard multiple else { return false }
            let words = source.trimmedStart(first)
            return source.itemMark(words) != nil || line.quote != nil || source.headingMarks(words) != nil
                || source.footnote(words) != nil || source.starts(words, with: "<!--")
        }
    }

    var isFence: Bool {
        if case .fence = self { return true }
        return false
    }

    /// The code within its words, in the order it's written.
    var inlineCode: [Range<Int>] {
        func code(_ pieces: [Markup.Piece]) -> [Range<Int>] {
            pieces.compactMap { $0.look.voice == .code ? $0.at : nil }
        }
        switch self {
        case .line(let line): return code(line.pieces)
        case .table(let table):
            return table.head.flatMap(code) + table.rows.flatMap { $0.flatMap(code) }
        case .fence: return []
        }
    }
}

private extension Source {
    func hasMention(in range: Range<Int>, outside block: Markup.Block) -> Bool {
        // The first letter is enough to know there's a name.
        marks("@", in: range, outside: block).contains {
            $0 + 1 < range.upperBound && Ascii.isLetter(bytes[$0 + 1])
        }
    }

    /// Where `mark` stands outside code as the start of a word, which the
    /// stars around it don't set apart from one before them.
    func marks(_ mark: Unicode.Scalar, in range: Range<Int>, outside block: Markup.Block) -> [Int] {
        var code = block.inlineCode[...]
        return range.filter { at in
            guard bytes[at] == UInt8(ascii: mark) else { return false }
            while let first = code.first, first.upperBound <= at { code.removeFirst() }
            if code.first?.contains(at) == true { return false }
            guard let before = last(0..<beforeEmphasis(at)) else { return true }
            return before.scalar == "(" || before.scalar.properties.isWhitespace
        }
    }

    /// Byte index of the card marker on a generated final line.
    var pageCardLine: Int? {
        let body = trimmedEnd(all)
        guard let newline = bytes[body].lastIndex(of: Ascii.newline) else { return nil }
        let line = (newline + 1)..<body.upperBound
        guard starts(line, with: "from projects · #") || starts(line, with: "from board · #"),
            let mark = bytes[line].firstIndex(of: UInt8(ascii: "#")),
            mark + 1 < line.upperBound, bytes[(mark + 1)..<line.upperBound].allSatisfy(Ascii.isDigit)
        else { return nil }
        return mark
    }

    /// The card the `#` at `at` names, if it's one's.
    func card(at: Int) -> Int? {
        let digits = count(at + 1..<bytes.count, while: Ascii.isDigit)
        guard (1...12).contains(digits), !isAfterRun(at) else { return nil }
        let end = at + 1 + digits
        let after = end + count(end..<bytes.count) { $0 == UInt8(ascii: "_") }
        if let next = first(after..<bytes.count)?.scalar, next.isWordly || next == "-" || next == "#" {
            return nil
        }
        return Int(text(at + 1..<end)).flatMap { $0 > 0 ? $0 : nil }
    }

    /// Whether a number at `at` is a run's: "run #5".
    private func isAfterRun(_ at: Int) -> Bool {
        var end = at
        while let before = last(0..<end), before.scalar.properties.isWhitespace || "*_~".unicodeScalars.contains(before.scalar) {
            end -= before.length
        }
        var start = end
        while let before = last(0..<start), before.scalar.isWordly { start -= before.length }
        return end < at && ["run", "runs"].contains(text(start..<end).lowercased())
    }

    private func beforeEmphasis(_ at: Int) -> Int {
        var start = at
        while start > 0, "*_~".utf8.contains(bytes[start - 1]) { start -= 1 }
        return start
    }
}
