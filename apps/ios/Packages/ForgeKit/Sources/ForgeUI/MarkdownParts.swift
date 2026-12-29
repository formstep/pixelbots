import ForgeText
import SwiftUI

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
                if piece.look.voice == .marker {
                    hang += piece.at.count
                    own.append(Marker(markup.text(piece.at)))
                } else if let last = own.last {
                    hang += markup.columns(piece.at)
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
    func words(in markup: Markup) -> ArraySlice<Markup.Piece> {
        isItem ? pieces.dropFirst(isDone(in: markup) == nil ? 1 : 3) : pieces[...]
    }
}
