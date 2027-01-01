import ForgeWire

/// The documents of a factory, grouped by what they are. A pinned one is
/// under Pinned only.
public struct Knowledge: Sendable {
    public struct Group: Hashable, Sendable {
        public var name: String
        public var documents: [DocumentInfo]
    }

    public let groups: [Group]

    /// The Mac's factory page excludes documents shown in a project's Files.
    public init(factory documents: [DocumentInfo]) {
        self.init(documents.filter { $0.project == nil })
    }

    public init(_ documents: [DocumentInfo]) {
        let rest = documents.filter { !$0.pinned }
        groups = [
            Group(name: "Pinned", documents: documents.filter(\.pinned)),
            Group(
                name: "Documents",
                documents: rest.filter { $0.kind == .known(.glossary) }
                    + rest.filter { $0.kind != .known(.glossary) && Self.name(of: $0.kind) == "Documents" }),
            Group(name: "Specs", documents: rest.filter { Self.name(of: $0.kind) == "Specs" }),
            // Each begins with its number. The last one holds, so it's first.
            Group(
                name: "Decisions",
                documents: rest.filter { Self.name(of: $0.kind) == "Decisions" }
                    .sorted { $0.path > $1.path }),
        ].filter { !$0.documents.isEmpty }
    }

    /// The one to show first: the glossary, where every other one starts.
    public var first: DocumentInfo? {
        let all = groups.flatMap(\.documents)
        return all.first { $0.kind == .known(.glossary) } ?? all.first
    }

    /// Those whose name has `words`; a glossary stays, since its terms are
    /// looked through too.
    public func groups(with words: String) -> [Group] {
        let words = words.split(whereSeparator: \.isWhitespace).map { $0.lowercased() }
        return groups.compactMap { group in
            let documents = group.documents.filter { document in
                document.kind == .known(.glossary)
                    || words.allSatisfy(document.title.lowercased().contains)
            }
            return documents.isEmpty ? nil : Group(name: group.name, documents: documents)
        }
    }

    private static func name(of kind: Word<DocumentInfo.Kind>) -> String {
        switch kind {
        case .known(.decision): "Decisions"
        case .known(.brief): "Specs"
        case .known(.glossary), .known(.product), .known(.design), .other: "Documents"
        }
    }
}

/// A document's name without the number a decision's begins with.
public struct Titled: Hashable, Sendable {
    /// `3`, of `3. Semicolons in exports` and of `ADR 3: Semicolons`.
    public let number: String?
    public let words: String

    public init(_ document: DocumentInfo) {
        let title = inALine(document.title)
        let bare = title.hasPrefix("ADR ") ? title.dropFirst(4) : title[...]
        let number = bare.prefix(while: \.isNumber)
        let rest = bare.dropFirst(number.count)
        guard document.kind == .known(.decision), !number.isEmpty,
            let mark = rest.first, ".:".contains(mark)
        else {
            (self.number, words) = (nil, title)
            return
        }
        self.number = String(number)
        words = String(rest.dropFirst().drop(while: \.isWhitespace))
    }
}

extension String {
    /// Without a first heading that says the document's own name again.
    public func withoutTitle(_ title: String) -> String {
        guard let own = headed, own.title == inALine(title) else { return self }
        return own.rest
    }

    /// The heading a Markdown text begins with, and what's under it.
    public var headed: (title: String, rest: String)? {
        let text = drop(while: \.isWhitespace)
        guard text.hasPrefix("# ") else { return nil }
        let line = text.prefix { !$0.isNewline }
        return (
            inALine(String(line.dropFirst(2))),
            String(text.dropFirst(line.count).drop(while: \.isNewline))
        )
    }
}
