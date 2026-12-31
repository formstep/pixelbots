/// The terms of a glossary, from its Markdown: the first two columns of its
/// tables. The third says where the code has them, which isn't for reading.
public struct Glossary: Hashable, Sendable {
    public struct Term: Hashable, Sendable {
        public var name: String
        /// Markdown.
        public var meaning: String
    }

    public let terms: [Term]

    public init(_ text: String) {
        var isTable = false
        terms = text.split(separator: "\n", omittingEmptySubsequences: false).compactMap { line in
            guard let cells = Self.cells(line), cells.count >= 2 else {
                isTable = false
                return nil
            }
            // `|---|---|` stands under the table's head, which is no term.
            if cells.allSatisfy({ !$0.isEmpty && $0.allSatisfy { "-: ".contains($0) } }) {
                isTable = true
                return nil
            }
            return isTable && !cells[0].isEmpty ? Term(name: cells[0], meaning: cells[1]) : nil
        }
    }

    /// The terms with `words` in their name first, then those with it in
    /// their meaning; without words, all by name.
    public func terms(with words: String) -> [Term] {
        let words = words.trimmed
        let sorted = terms.sorted { $0.name.lowercased() < $1.name.lowercased() }
        guard !words.isEmpty else { return sorted }
        let has = { (text: String) in text.lowercased().contains(words.lowercased()) }
        return sorted.filter { has($0.name) } + sorted.filter { !has($0.name) && has($0.meaning) }
    }

    /// What stands between the bars of a table's row. `\|` is a bar in it.
    private static func cells(_ line: Substring) -> [String]? {
        let line = String(line).trimmed
        guard line.hasPrefix("|") else { return nil }
        var cells = [""]
        var isEscaped = false
        for character in line.dropFirst() {
            if character == "|", !isEscaped {
                cells.append("")
            } else {
                if character == "|" { cells[cells.count - 1].removeLast() }
                cells[cells.count - 1].append(character)
            }
            isEscaped = character == "\\" && !isEscaped
        }
        if cells.last?.trimmed.isEmpty == true { cells.removeLast() }
        return cells.map(\.trimmed)
    }
}

extension String {
    fileprivate var trimmed: String {
        String(drop { $0.isWhitespace }.reversed().drop { $0.isWhitespace }.reversed())
    }
}
