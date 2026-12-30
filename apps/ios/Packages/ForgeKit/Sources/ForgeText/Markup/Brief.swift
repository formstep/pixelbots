// Markdown where there's room for a line or two: its words, without its
// marks. Ports of the Mac's crates/forge-text/src/markup/brief.rs and gist.rs,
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

/// The words of a message from its first sentence on, where there's room for
/// more than that: a heading over it is left out, and what follows isn't.
/// One without a sentence begins as `beginning` says.
public func fromFirstSentence(_ text: String) -> String? {
    let markup = Markup(marked(text, .many))
    let paragraphs = markup.paragraphs.map { lines in
        (
            isHeading: lines[0].isHeading,
            words: lines.map { markup.words($0.pieces) }.filter { !$0.isEmpty }
        )
    }.filter { !$0.words.isEmpty }
    guard !paragraphs.isEmpty else { return beginning(of: text) }
    let first = paragraphs.firstIndex { !$0.isHeading } ?? 0
    return paragraphs[first...].flatMap(\.words).joined(separator: " ")
}

private func wordsOfLines(_ text: String) -> [String] {
    let markup = Markup(marked(text, .many))
    return markup.said.map { markup.words($0.pieces) }.filter { !$0.isEmpty }
}

/// The first sentence of `reply`, with any of one word before it. What that
/// is, crates/forge-testkit/src/overview.rs says for the Mac, forged and this
/// app; crates/forge/tests/phone/first-sentences.json has its examples. None
/// of a reply without words.
func gist(_ reply: String) -> String? {
    let markup = Markup(marked(reply, .many))
    let paragraphs = markup.paragraphs
    return markup.first(of: paragraphs.filter { !$0[0].isHeading })
        ?? paragraphs.lazy.compactMap { markup.first(of: [$0]) }.first
}

/// A drawn character, and how it looks.
private struct Drawn {
    let scalar: Unicode.Scalar
    let look: Markup.Look

    var isBlank: Bool { scalar.properties.isWhitespace }

    /// Whether it and `next`, right after it, are in one stretch that's
    /// marked up.
    func isInOneStretch(with next: Drawn) -> Bool {
        look.bold && next.look.bold || look.italic && next.look.italic
            || look.voice == next.look.voice && look.voice != .words
    }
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

    /// Its lines outside tables and code that are read as one: a heading, or
    /// what goes on from one line to the next. None is empty.
    fileprivate var paragraphs: [[Line]] {
        var found: [[Line]] = []
        var above: Line?
        for block in blocks {
            guard case .line(let line) = block, line.rule != .across, !line.isBlank else {
                above = nil
                continue
            }
            if let above, !above.isHeading, !line.isHeading, !line.isItem, above.quote == line.quote {
                found[found.count - 1].append(line)
            } else {
                found.append([line])
            }
            above = line
        }
        return found
    }

    /// The sentences `paragraphs` start with, up to one of more than a word.
    fileprivate func first(of paragraphs: [[Line]]) -> String? {
        var found: [String] = []
        for lines in paragraphs {
            let drawn = drawn(lines)
            var words = String.UnicodeScalarView()
            for at in drawn.indices {
                words.append(drawn[at].scalar)
                guard at + 1 == drawn.count || Self.ends(drawn, at) else { continue }
                let sentence = flowing(String(words))
                if !sentence.isEmpty { found.append(sentence) }
                if sentence.contains(" ") { return found.joined(separator: " ") }
                words.removeAll()
            }
        }
        return found.isEmpty ? nil : found.joined(separator: " ")
    }

    /// The characters of `lines` that are words, a blank between each two.
    private func drawn(_ lines: [Line]) -> [Drawn] {
        let lines = lines.map { line in
            line.pieces.filter(keeps).flatMap { piece in
                text(piece.at).unicodeScalars.map { Drawn(scalar: $0, look: piece.look) }
            }
        }
        return Array(lines.joined(separator: [Drawn(scalar: " ", look: Look())]))
    }

    /// Whether a sentence ends at `at`, with more of its paragraph after it:
    /// at a stop before a blank and what may start another. Not within a
    /// stretch that's marked up, and never within struck words, however many
    /// pieces they're in: the rest would read as if it stood.
    private static func ends(_ drawn: [Drawn], _ at: Int) -> Bool {
        let next = drawn[at + 1]
        guard !drawn[at].look.struck, next.isBlank, !drawn[at].isInOneStretch(with: next) else {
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
