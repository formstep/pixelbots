import ForgeWire

/// A project's kept files and disk documents, each with its own reader and identity.
public struct ProjectFiles: Sendable {
    public enum ID: Hashable, Sendable {
        case file(Int), document(Int)
    }

    public enum Entry: Identifiable, Hashable, Sendable {
        case file(FileInfo), document(DocumentInfo)

        public var id: ID {
            switch self {
            case .file(let file): .file(file.number)
            case .document(let document): .document(document.id)
            }
        }

        public var by: String? {
            switch self {
            case .file(let file): file.newest.by
            case .document(let document): document.by
            }
        }

        public var atMs: Int? {
            switch self {
            case .file(let file): file.newest.atMs
            case .document(let document): document.atMs
            }
        }

        private var pinned: Bool {
            if case .document(let document) = self { document.pinned } else { false }
        }

        fileprivate func precedes(_ other: Self) -> Bool {
            if pinned != other.pinned { return pinned }
            switch (atMs, other.atMs) {
            case (.some(let a), .some(let b)) where a != b: return a > b
            case (.some, .none): return true
            case (.none, .some): return false
            default: return false // Preserve the server's order for ties.
            }
        }
    }

    public let entries: [Entry]

    public init(project: String, files: [FileInfo], documents: [DocumentInfo]) {
        entries = (files.filter { $0.project == project }.map(Entry.file)
            + documents.filter { $0.project == project }.map(Entry.document))
            .sorted { $0.precedes($1) }
    }
}
