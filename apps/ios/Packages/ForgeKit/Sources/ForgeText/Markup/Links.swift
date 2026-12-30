// Links and pictures in a line, as crates/forge-text/src/markup/link.rs reads
// them: `[words](address)`, `![words](address)` and a bare address. `[a][b]`
// is found too, as it stays as written.

struct FoundLink {
    /// Whether it's a picture's, which is never loaded.
    let isPicture: Bool
    /// Its words, between the brackets.
    let words: Range<Int>
    /// Its address, the parentheses too: right after the closing bracket.
    let address: Range<Int>

    /// Where its opening bracket is.
    var open: Int { words.lowerBound - 1 }

    /// Whether its words are its address, so one of them says both.
    func saysItsAddress(_ source: Source) -> Bool {
        !isPicture
            && source.bytes[words].elementsEqual(source.bytes[address].dropFirst().dropLast())
    }
}

/// What's in a line's brackets. A picture may stand in a link's words;
/// nothing else is in another of its own list.
struct FoundLinks {
    var links: [FoundLink] = []
    /// `[a][b]` and bare addresses: no mark in them is read.
    var written: [Range<Int>] = []

    /// Keeps `at` as written, whatever was found in it.
    fileprivate mutating func write(_ at: Range<Int>) {
        dropLinks(from: at.lowerBound)
        while let last = written.last, last.lowerBound >= at.lowerBound { written.removeLast() }
        written.append(at)
    }

    fileprivate mutating func dropLinks(from place: Int) {
        while let last = links.last, last.open >= place { links.removeLast() }
    }
}

extension Source {
    /// Whether it has something an address has at least one of: without it,
    /// `[a](b)` is words.
    private func isAddress(_ at: Range<Int>) -> Bool {
        bytes[at].contains { "/.:#".utf8.contains($0) }
    }

    /// The links among `tokens`, a line's marks in order.
    func links(_ tokens: [Token]) -> FoundLinks {
        var found = FoundLinks()
        guard tokens.contains(where: { $0.kind == .bracket }) else { return found }
        let closes = parentheses(tokens)
        var open: [Token] = []
        // The brackets closed last, for a `[b]` right after them.
        var before: Range<Int>?
        // Parentheses that end by here hold no address: those around them
        // were searched, and had none.
        var searched = 0
        var next = 0
        while next < tokens.count {
            let token = tokens[next]
            next += 1
            if token.kind == .bracket { open.append(token) }
            guard token.kind == .bracketEnd, let opening = open.popLast() else { continue }
            let brackets = opening.at..<token.at + 1
            let isFollowed = next < tokens.count && tokens[next].kind == .parenthesis
                && tokens[next].at == brackets.upperBound
            if isFollowed, let close = closes[next] {
                let link = FoundLink(
                    isPicture: opening.at > 0 && bytes[opening.at - 1] == UInt8(ascii: "!"),
                    words: opening.at + 1..<token.at,
                    address: brackets.upperBound..<tokens[close].at + 1)
                if link.isPicture {
                    found.dropLinks(from: opening.at)
                    found.links.append(link)
                    next = close + 1
                } else if opening.isClear, link.address.upperBound > searched,
                    hasWords(link, after: found.links.last)
                {
                    if isAddress(link.address) {
                        found.links.append(link)
                        next = close + 1
                    } else {
                        searched = link.address.upperBound
                    }
                }
            } else if let first = before, first.upperBound == brackets.lowerBound {
                found.write(first.lowerBound..<brackets.upperBound)
            }
            before = brackets
        }
        found.links.sort { $0.open < $1.open }
        return found
    }

    /// Whether `link`, after the link `last`, has words and no link in them.
    /// A picture may be in them.
    private func hasWords(_ link: FoundLink, after last: FoundLink?) -> Bool {
        guard let first = first(link.words), !first.scalar.properties.isWhitespace else {
            return false
        }
        return last.map { $0.isPicture || $0.open < link.open } ?? true
    }

    /// For each opening parenthesis, the one that closes it.
    private func parentheses(_ tokens: [Token]) -> [Int: Int] {
        var closes: [Int: Int] = [:]
        var open: [Int] = []
        for (place, token) in tokens.enumerated() {
            if token.kind == .parenthesis {
                open.append(place)
            } else if token.kind == .parenthesisEnd, let start = open.popLast() {
                closes[start] = place
            }
        }
        return closes
    }

    /// The brackets an address may have, each closed by the one at its place.
    private static let opening = Array("([{".unicodeScalars)
    private static let closing = Array(")]}".unicodeScalars)

    /// The bare address that starts at the first of `at`, if one does,
    /// without a sentence's punctuation. A bracket that opens in it may close
    /// in it; one that doesn't ends it.
    func address(_ at: Range<Int>) -> Range<Int>? {
        guard let scheme = ["https://", "http://"].first(where: { starts(at, with: $0) }) else {
            return nil
        }
        var open = [0, 0, 0]
        var to = at.lowerBound
        while let next = first(to..<at.upperBound), !next.scalar.properties.isWhitespace {
            if "<>\"'`*\\".unicodeScalars.contains(next.scalar) { break }
            if let kind = Self.opening.firstIndex(of: next.scalar) { open[kind] += 1 }
            if let kind = Self.closing.firstIndex(of: next.scalar) {
                guard open[kind] > 0 else { break }
                open[kind] -= 1
            }
            to += next.length
        }
        while to > at.lowerBound, ".,;:!?".utf8.contains(bytes[to - 1]) { to -= 1 }
        return to - at.lowerBound > scheme.utf8.count ? at.lowerBound..<to : nil
    }

    /// What stands between the brackets of `[a]: …`.
    private func label(_ words: Range<Int>) -> Range<Int>? {
        guard starts(words, with: "["), let end = find("]:", in: words.lowerBound + 1..<words.upperBound)
        else { return nil }
        let label = words.lowerBound + 1..<end
        guard !label.isEmpty, !bytes[label].contains(where: { "[]".utf8.contains($0) })
        else { return nil }
        return label
    }

    /// The `[^1]` of a footnote, `[^1]: …`. The words after it are read.
    func footnote(_ words: Range<Int>) -> Range<Int>? {
        guard starts(words, with: "[^"), let label = label(words), label.count > 1 else { return nil }
        return words.lowerBound..<label.upperBound + 1
    }

    /// Where the `[a]:` ends, if `words` say where `[a]` elsewhere points:
    /// `[a]: https://…`. Only an address is read in what follows it.
    func definition(_ words: Range<Int>) -> Int? {
        guard let label = label(words), !starts(label, with: "^") else { return nil }
        let end = label.upperBound + 2
        let rest = trimmedStart(end..<words.upperBound)
        var address = rest.lowerBound
        while let next = first(address..<rest.upperBound), !next.scalar.properties.isWhitespace {
            address += next.length
        }
        return isAddress(rest.lowerBound..<address) ? end : nil
    }
}
