// Markdown where there's room for a line or two: its words, without its
// marks. Ports of the Mac's crates/forge/src/tui/markup/brief.rs and gist.rs,
// so that both say the same (docs/spec-ios.md §8.6).

/// All the words of `text` in a line, without its tables, its code blocks
/// and where its links point. `~~` stays, or struck words would say the
/// opposite. None if it has no words.
public func brief(_ text: String) -> String? {
    let words = wordsOfLines(text).joined(separator: " ")
    return words.isEmpty ? nil : words
}

/// The same, or `text` as it's written if it has no words.
public func briefOrWritten(_ text: String) -> String {
    brief(text) ?? flowing(text)
}

/// The first line of `text` that has words, without its marks.
func firstLine(of text: String) -> String? {
    wordsOfLines(text).first
}

/// How a message begins: its first sentence. One that has none, as it's all
/// code or a table, begins with the first line of that, and never with
/// nothing: the line would seem to be about an older message.
func beginning(of text: String) -> String? {
    if let gist = gist(text) { return gist }
    let markup = Markup(marked(text, .many))
    for block in markup.blocks {
        let words: String? = switch block {
        case .fence(let fence): fence.code.lazy.map { flowing(markup.text($0)) }.first { !$0.isEmpty }
        case .table(let table):
            table.head.map { markup.words($0) }.filter { !$0.isEmpty }.joined(separator: ", ")
        case .line: nil
        }
        if let words, !words.isEmpty { return words }
    }
    return start(of: text)
}

private func wordsOfLines(_ text: String) -> [String] {
    let markup = Markup(marked(text, .many))
    return markup.said.map { markup.words($0.pieces) }.filter { !$0.isEmpty }
}

/// The first sentence of `reply` that says something. A heading, a table and
/// code are passed over for the words after them, and so is a sentence of
/// one word, as `Hi!` is, if there's another. None of a reply without words.
func gist(_ reply: String) -> String? {
    let markup = Markup(marked(reply, .many))
    let said = markup.said.lazy.filter { !$0.isHeading }.flatMap(markup.sentences)
    return said.first { $0.contains(" ") } ?? said.first
        ?? markup.said.lazy.flatMap(markup.sentences).first
}

/// A drawn character, and the piece of its line it's in.
private struct Drawn {
    let scalar: Unicode.Scalar
    let piece: Int
    let look: Markup.Look

    var isBlank: Bool { scalar.properties.isWhitespace }
}

extension Markup {
    /// Its lines outside tables and code.
    fileprivate var said: [Line] {
        blocks.compactMap { block in
            if case .line(let line) = block, line.rule != .across { line } else { nil }
        }
    }

    /// Whether a piece is words, and no mark. A task's box is a mark.
    private func keeps(_ piece: Piece) -> Bool {
        switch piece.look.voice {
        case .words, .heading, .link, .code: true
        case .mark: text(piece.at) == "~~"
        default: false
        }
    }

    /// The words of `pieces`, in a line.
    fileprivate func words(_ pieces: [Piece]) -> String {
        let words = pieces.map { piece in
            keeps(piece) ? text(piece.at) : piece.look.voice == .lineBreak ? " " : ""
        }
        return flowing(words.joined())
    }

    /// The sentences of a line, in order.
    fileprivate func sentences(_ line: Line) -> [String] {
        var drawn: [Drawn] = []
        for (at, piece) in line.pieces.enumerated() {
            let words = keeps(piece) ? text(piece.at) : piece.look.voice == .blank ? " " : ""
            drawn += words.unicodeScalars.map { Drawn(scalar: $0, piece: at, look: piece.look) }
        }
        var (found, words) = ([String](), String.UnicodeScalarView())
        for at in drawn.indices {
            words.append(drawn[at].scalar)
            guard at + 1 == drawn.count || Self.ends(drawn, at) else { continue }
            let sentence = flowing(String(words))
            if !sentence.isEmpty { found.append(sentence) }
            words.removeAll()
        }
        return found
    }

    /// Whether a sentence ends at `at`, with more of its line after it: at a
    /// stop before a blank and what may start another. Not within a stretch
    /// that's marked up, and never within struck words, however many pieces
    /// they're in: the rest would read as if it stood.
    private static func ends(_ drawn: [Drawn], _ at: Int) -> Bool {
        let next = drawn[at + 1]
        guard !drawn[at].look.struck, next.isBlank, next.piece != drawn[at].piece || next.look == Look() else {
            return false
        }
        let closes = { (one: Drawn) in
            "\"')”’".unicodeScalars.contains(one.scalar)
                || one.look.voice == .mark && one.scalar == "~"
        }
        guard let last = drawn[...at].last(where: { !closes($0) }), last.look.voice != .code,
            ".!?…".unicodeScalars.contains(last.scalar)
        else { return false }
        let after = drawn[(at + 1)...].first { !$0.isBlank }
        return !(after?.scalar.properties.isLowercase ?? false)
    }
}
