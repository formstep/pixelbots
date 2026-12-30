// Code blocks and tables, as crates/forge-text/src/markup/fence.rs and
// crates/forge-text/src/code/table.rs read them.

/// The marks that open a code block, which as many close.
struct FenceMarks {
    let mark: UInt8
    let count: Int
}

extension Source {
    /// The marks of the code block `words`, a line without the spaces before
    /// it, opens, if it does.
    func fenceMarks(_ words: Range<Int>) -> FenceMarks? {
        guard let mark = byte(words.lowerBound, before: words.upperBound), "`~".utf8.contains(mark)
        else { return nil }
        let count = count(words) { $0 == mark }
        guard count >= 3, !bytes[words].dropFirst(count).contains(mark) else { return nil }
        return FenceMarks(mark: mark, count: count)
    }

    func closes(_ line: Range<Int>, _ marks: FenceMarks) -> Bool {
        let words = trimmed(line)
        return words.count >= marks.count && bytes[words].allSatisfy { $0 == marks.mark }
    }

    /// The code block the first of `lines` opens, and how many of them it
    /// takes. Where it stands is the reader's to say.
    func fence(
        _ lines: ArraySlice<Range<Int>>, opening: Range<Int>
    ) -> (Markup.Fence, Int)? {
        let first = lines[lines.startIndex]
        guard let marks = fenceMarks(opening) else { return nil }
        let columns = bytes[first.lowerBound..<opening.lowerBound].reduce(0) {
            $0 + ($1 == Ascii.tab ? Self.tab : 1)
        }
        let rest = lines.dropFirst()
        let end = rest.firstIndex { closes($0, marks) }
        let code = rest[..<(end ?? rest.endIndex)].map { line in
            var left = columns
            var start = line.lowerBound
            while start < line.upperBound, bytes[start] == Ascii.space || bytes[start] == Ascii.tab {
                let width = bytes[start] == Ascii.tab ? Self.tab : 1
                guard width <= left else { break }
                left -= width
                start += 1
            }
            return start..<line.upperBound
        }
        let fence = Markup.Fence(
            language: trimmed(opening.lowerBound + marks.count..<first.upperBound), code: code,
            isClosed: end != nil)
        return (fence, code.count + (end == nil ? 1 : 2))
    }

    // MARK: Tables

    /// The most bytes a table's headings may be repeated in, and how many
    /// times a longer table's own length they may take.
    private static let repeated = 64 * 1024
    private static let times = 16

    /// Whether a `|` parts the words of `line`, wherever it stands.
    func isRow(_ line: Range<Int>) -> Bool {
        cells(line) != nil
    }

    /// The table the first of `lines` starts, and how many of them it takes.
    /// None in place of the table where it would be drawn far beyond its own
    /// length: it stays as written. The lines are all in one quote, without
    /// its marks.
    func table(_ lines: ArraySlice<Range<Int>>, indent: Int) -> (Markup.Table?, Int)? {
        guard lines.count >= 2 else { return nil }
        let head = lines[lines.startIndex]
        guard let heads = row(head), let separators = row(lines[lines.startIndex + 1]) else {
            return nil
        }
        var columns: [Markup.Align] = []
        for cell in separators {
            guard let align = align(cell) else { return nil }
            columns.append(align)
        }
        guard !heads.isEmpty, columns.count == heads.count else { return nil }
        var rows: [[Range<Int>]] = []
        for line in lines.dropFirst(2) {
            guard let cells = row(line) else { break }
            rows.append(cells)
        }
        let taken = rows.count + 2
        let widest = rows.map(\.count).max() ?? 0
        columns += Array(repeating: .left, count: max(0, widest - columns.count))

        let own = lines[lines.startIndex + taken - 1].upperBound - head.lowerBound
        let drawn = rows.count * (head.count + columns.count)
        if drawn > Self.repeated, drawn > own * Self.times { return (nil, taken) }
        let table = Markup.Table(
            indent: indent, columns: columns,
            head: heads.map { read($0, Markup.Look(bold: true)) },
            rows: rows.map { $0.map { read($0, Markup.Look()) } })
        return (table, taken)
    }

    /// The cells of a row, unless a quote starts there, which ends a table.
    private func row(_ line: Range<Int>) -> [Range<Int>]? {
        quotes(trimmedStart(line)) == nil ? cells(line) : nil
    }

    /// A row's cells, each without the spaces around it: between its `|`s,
    /// except one after a backslash or in code. The outer ones may be left
    /// out, but one that parts something must be there.
    private func cells(_ line: Range<Int>) -> [Range<Int>]? {
        let row = trimmed(line)
        guard bytes[row].contains(UInt8(ascii: "|")) else { return nil }
        var codes = codes(row, .ended).map(\.at)[...]
        var cells: [Range<Int>] = []
        var hasPipe = starts(row, with: "|")
        var from = row.lowerBound + (hasPipe ? 1 : 0)
        var at = from
        while at < row.upperBound {
            if let code = codes.first, code.lowerBound == at {
                codes.removeFirst()
                at = code.upperBound
                continue
            }
            if bytes[at] == UInt8(ascii: "|") {
                hasPipe = true
                cells.append(trimmed(from..<at))
                from = at + 1
            } else if bytes[at] == UInt8(ascii: "\\"),
                let next = byte(at + 1, before: row.upperBound), "|\\".utf8.contains(next)
            {
                at += 1
            }
            at += 1
        }
        if from < row.upperBound { cells.append(trimmed(from..<row.upperBound)) }
        return hasPipe ? cells : nil
    }

    /// What a cell of the row under the headings says: dashes, with a `:` at
    /// the side its column's words stand at.
    private func align(_ cell: Range<Int>) -> Markup.Align? {
        var dashes = bytes[cell]
        let colon = UInt8(ascii: ":")
        let isLeft = dashes.first == colon
        if isLeft { dashes = dashes.dropFirst() }
        let isRight = dashes.last == colon
        if isRight { dashes = dashes.dropLast() }
        guard !dashes.isEmpty, dashes.allSatisfy({ $0 == UInt8(ascii: "-") }) else { return nil }
        return isRight ? (isLeft ? .center : .right) : .left
    }

    private func read(_ at: Range<Int>, _ look: Markup.Look) -> Markup.Cell {
        // A comment ends in its cell, or it isn't one.
        let comments = lastEnd(of: "-->", in: at)
        var pieces: [Markup.Piece] = []
        _ = Words(
            source: self, at: at, look: look, end: .ended, scope: .cell, comments: comments,
            firstComment: comments
        ).read(&pieces)
        return pieces
    }
}
