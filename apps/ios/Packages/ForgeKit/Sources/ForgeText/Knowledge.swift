import ForgeWire

/// The documents of a factory, grouped by what they are. A pinned one is
/// under Pinned only.
public struct Knowledge: Sendable {
    public struct Group: Hashable, Sendable {
        public var name: String
        public var documents: [DocumentInfo]
    }

    public let groups: [Group]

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

    private static func name(of kind: Word<DocumentInfo.Kind>) -> String {
        switch kind {
        case .known(.decision): "Decisions"
        case .known(.brief): "Specs"
        case .known(.glossary), .known(.product), .known(.design), .other: "Documents"
        }
    }
}
