// A port of crates/forge/src/tui/markup/syntax.rs, which its fixture,
// crates/forge/tests/phone/syntax.json, keeps the same.

/// What the words of a code block are, for their color. It knows a language
/// by its words and marks, not its grammar. A language it doesn't know is
/// plain.
public struct Syntax {
    public enum Part: String, Sendable {
        case plain, keyword, type
        /// What's called, a setting's key, a command.
        case name
        case text, number, comment
        /// A line a diff adds, or removes.
        case added, removed
    }

    public struct Stretch: Hashable, Sendable {
        /// Its bytes in the line.
        public let at: Range<Int>
        public let part: Part
    }

    /// What the last line left open.
    private struct Open {
        let until: String
        let part: Part
    }

    private let language: Language?
    private var open: Open?

    /// A reader of what a code block names as its `language`.
    public init(_ language: String) {
        // `rust,ignore` and `ts title=x` name one too.
        let named = language.unicodeScalars.prefix {
            !$0.properties.isWhitespace && !",{:".unicodeScalars.contains($0)
        }
        let name = String(named).lowercased()
        self.language = Language.all.first { $0.names.contains(name) }
    }

    /// Whether it's a language whose parts are told apart.
    public var knows: Bool { language != nil }

    /// The parts of `line`, in order, from its first byte to its last. Each
    /// line is read after the ones above it.
    public mutating func line(_ line: String) -> [Stretch] {
        let line = Source(line)
        guard !line.bytes.isEmpty else { return [] }
        guard let language else { return [Stretch(at: line.all, part: .plain)] }
        if language.words == .diff { return [Stretch(at: line.all, part: line.diffed)] }
        var parts: [Stretch] = []
        var place = 0
        while place < line.bytes.count {
            let (end, part): (Int, Part)
            if let open {
                self.open = nil
                (end, part) = goesOn(line, from: place, open)
            } else {
                (end, part) = next(language, line, place)
            }
            if let last = parts.last, last.part == part {
                parts[parts.count - 1] = Stretch(at: last.at.lowerBound..<end, part: part)
            } else {
                parts.append(Stretch(at: place..<end, part: part))
            }
            place = end
        }
        return parts
    }

    /// Where what's `open` ends in `line`, looked for from `from`; the
    /// line's end if it goes on below.
    private mutating func goesOn(_ line: Source, from: Int, _ open: Open) -> (Int, Part) {
        if let end = line.closed(from: from, open.until) { return (end, open.part) }
        self.open = open
        return (line.bytes.count, open.part)
    }

    /// The part that starts at `place`, and where it ends.
    private mutating func next(
        _ language: Language, _ line: Source, _ place: Int
    ) -> (Int, Part) {
        let rest = place..<line.bytes.count
        guard let (first, length) = line.first(rest) else { return (rest.upperBound, .plain) }
        if language.comments(line, place) { return (rest.upperBound, .comment) }
        if let block = language.block, line.starts(rest, with: block.start) {
            let open = Open(until: block.end, part: .comment)
            return goesOn(line, from: place + block.start.utf8.count, open)
        }
        if let quote = language.quotes.first(where: { line.starts(rest, with: $0.mark) }) {
            let from = place + quote.mark.utf8.count
            if quote.isOverLines {
                return goesOn(line, from: from, Open(until: quote.mark, part: .text))
            }
            let end = line.closed(from: from, quote.mark) ?? rest.upperBound
            return (end, language.keyed(line, place..<end) ?? .text)
        }
        if first == "'", language.words == .code { return (line.character(place), .text) }
        if ("0"..."9").contains(first) {
            let end = line.end(of: rest) { $0.isWordly || $0 == "_" || $0 == "." }
            // `1..5` is a number, two dots and a number.
            return (line.find("..", in: place..<end) ?? end, .number)
        }
        if language.isWord(first) {
            let end = line.end(of: rest, while: language.isWord)
            return (end, language.word(line, place..<end))
        }
        return (place + length, .plain)
    }
}

extension Language {
    /// Whether a comment to the line's end starts at `place` of `line`.
    fileprivate func comments(_ line: Source, _ place: Int) -> Bool {
        guard let mark = comment, line.starts(place..<line.bytes.count, with: mark) else {
            return false
        }
        let before = line.last(0..<place)?.scalar
        // `$#` and `a#b` are no comment, nor is an address's `//`.
        return switch mark {
        case "#": before.map(\.properties.isWhitespace) ?? true
        case "//": before != ":"
        default: true
        }
    }

    fileprivate func isWord(_ scalar: Unicode.Scalar) -> Bool {
        let more =
            switch words {
            case .keys: "_-."
            case .shell: "_-./"
            default: "_"
            }
        return scalar.isWordly || more.unicodeScalars.contains(scalar)
    }

    /// What the word of `line` at `at` is.
    fileprivate func word(_ line: Source, _ at: Range<Int>) -> Syntax.Part {
        let word = line.text(at)
        if keywords.contains(words == .query ? word.lowercased() : word) { return .keyword }
        let after = at.upperBound..<line.bytes.count
        switch words {
        case .keys: return keyed(line, at) ?? .plain
        case .shell: return line.startsACommand(at.lowerBound) ? .name : .plain
        case .code:
            if line.starts(after, with: "(") || line.starts(after, with: "!(") { return .name }
            let isCapital = word.unicodeScalars.first?.properties.isUppercase ?? false
            return isCapital || Self.builtIn.contains(word) ? .type : .plain
        case .query: return line.starts(after, with: "(") ? .name : .plain
        case .diff: return .plain
        }
    }

    /// A key, if `line` has one at `at`: at its start, or where a new one
    /// may stand, and before the mark that sets it.
    fileprivate func keyed(_ line: Source, _ at: Range<Int>) -> Syntax.Part? {
        guard case .keys(let mark) = words else { return nil }
        let before = line.trimmedEnd(0..<at.lowerBound)
        let after = at.upperBound..<line.bytes.count
        let starts = before.isEmpty || ["{", ",", "-"].contains { line.ends(before, with: $0) }
        let sets = line.starts(line.trimmedStart(after), with: mark)
        // `[table]` names one, on a line of its own.
        let isTable = mark == "=" && line.bytes[before].allSatisfy { $0 == UInt8(ascii: "[") }
        let isNamed = isTable && !before.isEmpty && line.starts(after, with: "]")
        return starts && sets || isNamed ? .name : nil
    }
}

extension Source {
    fileprivate func end(of at: Range<Int>, while isSo: (Unicode.Scalar) -> Bool) -> Int {
        var end = at.lowerBound
        while let next = first(end..<at.upperBound), isSo(next.scalar) { end += next.length }
        return end
    }

    /// Whether what stands at `place` is a command's name.
    fileprivate func startsACommand(_ place: Int) -> Bool {
        let before = trimmedEnd(0..<place)
        return before.isEmpty || ["|", "&", ";", "("].contains { ends(before, with: $0) }
            || ["$", "%"].contains(text(before))
    }

    /// Where `mark` ends, from `from` on, past what a backslash keeps.
    fileprivate func closed(from: Int, _ mark: String) -> Int? {
        var place = from
        while let next = first(place..<bytes.count) {
            if starts(place..<bytes.count, with: mark) { return place + mark.utf8.count }
            place += next.length
            if next.scalar == "\\" { place += first(place..<bytes.count)?.length ?? 0 }
        }
        return nil
    }

    /// Where the character literal at `place` ends; just after its `'` if
    /// it's a lifetime.
    fileprivate func character(_ place: Int) -> Int {
        let from = place + 1
        guard let end = closed(from: from, "'"), let first = first(from..<end - 1) else {
            return from
        }
        return first.scalar == "\\" || first.length == end - 1 - from ? end : from
    }

    /// What a whole line of a diff is.
    fileprivate var diffed: Syntax.Part {
        let heads = ["+++", "---", "@@", "diff ", "index "]
        if heads.contains(where: { starts(all, with: $0) }) { return .comment }
        return switch bytes.first {
        case UInt8(ascii: "+"): .added
        case UInt8(ascii: "-"): .removed
        default: .plain
        }
    }
}
