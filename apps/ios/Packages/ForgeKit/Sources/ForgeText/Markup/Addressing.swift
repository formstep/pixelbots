/// `text` for a page's bot, unless it names someone outside code, be it a
/// name this factory doesn't know: the Mac says so when it's asked what
/// sending starts. It's `composer::to_bot` in Rust, which the Mac reads a
/// message by, and both are held to the same examples.
public func addressed(_ text: String, to bot: String) -> String {
    let source = Source(text)
    var reader = Reader(source: source)
    var lines = source.lines[...]
    var separator = " "
    let hasAt = source.bytes.contains(UInt8(ascii: "@"))
    while let first = lines.first {
        let (block, count) = reader.block(lines, .whole)
        let end = lines[lines.startIndex + count - 1].upperBound
        // A name on its line would make words of a fence or a table, or take
        // away the list that a quote further down is placed by.
        if first.lowerBound == 0,
            reader.isQuotedCode || reader.isLiteral
                || block.needsOwnLine(source, first, multiple: lines.count > 1)
        {
            separator = "\n"
        }
        if hasAt, !reader.isQuotedCode, !block.isFence,
            source.hasMention(in: first.lowerBound..<end, outside: block)
        {
            return text
        }
        if !hasAt { break }
        lines = lines.dropFirst(count)
    }
    return "@\(bot)\(separator)\(text)"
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
        var code = block.inlineCode[...]
        for at in range where bytes[at] == UInt8(ascii: "@") {
            guard at + 1 < range.upperBound, Ascii.isLetter(bytes[at + 1]) else { continue }
            while let first = code.first, first.upperBound <= at { code.removeFirst() }
            if code.first?.contains(at) == true { continue }

            // The first letter is enough to know there's a name, which the
            // stars around it don't set apart from a word before them.
            var start = at
            while start > 0, "*_~".utf8.contains(bytes[start - 1]) { start -= 1 }
            guard let before = last(0..<start) else { return true }
            if before.scalar == "(" || before.scalar.properties.isWhitespace { return true }
        }
        return false
    }
}
