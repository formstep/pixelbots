// Links in a line, as crates/forge/src/tui/markup/link.rs reads them:
// `[words](address)`. What only looks like one, an image and `[a][b]` are
// found too, as they stay as written.

struct FoundLink {
    /// Its words, between the brackets.
    let words: Range<Int>
    /// Its address, the parentheses too: right after the closing bracket.
    let address: Range<Int>

    /// Where its opening bracket is.
    var open: Int { words.lowerBound - 1 }

    /// Whether its words are its address, so one of them says both.
    func saysItsAddress(_ source: Source) -> Bool {
        source.bytes[words].elementsEqual(source.bytes[address].dropFirst().dropLast())
    }
}

/// What's in a line's brackets, each list in order and none in another of
/// its own list.
struct FoundLinks {
    var links: [FoundLink] = []
    /// Images and `[a][b]`: nothing in them is read.
    var written: [Range<Int>] = []

    /// Keeps `at` as written, whatever was found in it.
    fileprivate mutating func write(_ at: Range<Int>) {
        while let last = links.last, last.open >= at.lowerBound { links.removeLast() }
        while let last = written.last, last.lowerBound >= at.lowerBound { written.removeLast() }
        written.append(at)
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
                    words: opening.at + 1..<token.at,
                    address: brackets.upperBound..<tokens[close].at + 1)
                if opening.at > 0, bytes[opening.at - 1] == UInt8(ascii: "!") {
                    found.write(opening.at - 1..<link.address.upperBound)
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
        return found
    }

    /// Whether `link`, after the link `last`, has words and no link in them.
    private func hasWords(_ link: FoundLink, after last: FoundLink?) -> Bool {
        guard let first = first(link.words), !first.scalar.properties.isWhitespace else {
            return false
        }
        return last.map { $0.open < link.open } ?? true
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

    /// Whether `words` say where `[a]` elsewhere points, or are a footnote:
    /// `[a]: https://…`, `[^1]: …`.
    func defines(_ words: Range<Int>) -> Bool {
        guard starts(words, with: "["), let end = find("]:", in: words.lowerBound + 1..<words.upperBound)
        else { return false }
        let label = words.lowerBound + 1..<end
        guard !label.isEmpty, !bytes[label].contains(where: { "[]".utf8.contains($0) }) else {
            return false
        }
        if starts(label, with: "^") { return true }
        let rest = trimmedStart(end + 2..<words.upperBound)
        var address = rest.lowerBound
        while let next = first(address..<rest.upperBound), !next.scalar.properties.isWhitespace {
            address += next.length
        }
        return isAddress(rest.lowerBound..<address)
    }
}
