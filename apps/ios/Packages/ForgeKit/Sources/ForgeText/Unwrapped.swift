extension String {
    /// A document's Markdown with its paragraphs on one line each. A file is
    /// often wrapped at a hundred characters, where a chat's line breaks are
    /// meant. Code, tables, lists, quotes and headings keep their lines.
    public var unwrapped: String {
        var lines: [String] = []
        var fence: Substring?
        for line in split(separator: "\n", omittingEmptySubsequences: false) {
            let text = line.drop { $0 == " " }
            if let open = fence {
                lines.append(String(line))
                if text.hasPrefix(open), text.allSatisfy({ $0 == open.first || $0 == " " }) {
                    fence = nil
                }
                continue
            }
            if text.hasPrefix("```") || text.hasPrefix("~~~") {
                fence = text.prefix { $0 == text.first }
                lines.append(String(line))
                continue
            }
            if let last = lines.last, last.goesOn, line.goesOnFromBefore {
                lines[lines.count - 1] = last + " " + text
            } else {
                lines.append(String(line))
            }
        }
        return lines.joined(separator: "\n")
    }
}

extension StringProtocol {
    /// Whether the next line may belong to it.
    fileprivate var goesOn: Bool {
        let text = drop { $0 == " " }
        return !text.isEmpty && !["#", "|", "```", "~~~", "---", "***"].contains { text.hasPrefix($0) }
            // Two spaces or a backslash are how Markdown writes a break.
            && !hasSuffix("  ") && !hasSuffix("\\")
    }

    /// Whether it begins nothing of its own.
    fileprivate var goesOnFromBefore: Bool {
        let text = drop { $0 == " " }
        guard let first = text.first else { return false }
        if "#|>".contains(first) || text.hasPrefix("---") || text.hasPrefix("***") { return false }
        if "-*+".contains(first), text.dropFirst().first == " " { return false }
        let number = text.prefix { $0.isNumber }
        let after = text.dropFirst(number.count)
        return number.isEmpty || !(after.hasPrefix(". ") || after.hasPrefix(") "))
    }
}
