import Foundation

/// Existing names, read only in prose pieces of the Markdown reader. Nothing
/// here discovers destinations, normalizes a name or interprets a command.
public struct MessageNames: Equatable, Sendable {
    public struct Link: Equatable, Sendable {
        public let at: Range<Int>
        public let label: String
        public let destination: MessageDestination
    }

    private struct Name: Equatable, Sendable {
        let bytes: [UInt8]
        let label: String
        let destination: MessageDestination
    }
    private let names: [Name]

    public init(projects: [String] = [], cards: [Int: String] = [:], bots: [String] = [],
                files: [String: MessageDestination] = [:]) {
        var all: [(String, String, MessageDestination)] = []
        for name in projects {
            all += [(name, name, .project(name)), ("#" + name, name, .project(name))]
        }
        all += cards.map { ("#\($0.key)", $0.value, .card($0.key)) }
        all += bots.map { ("@" + $0, "@" + $0, .bot($0)) }
        all += files.map { ($0.key, $0.key, $0.value) }
        names = all.filter { !Self.hasHidden($0.0) && !Self.hasHidden($0.1) && !$0.0.isEmpty }
            .map { Name(bytes: Array($0.0.utf8), label: $0.1, destination: $0.2) }
            .sorted { a, b in
                if a.bytes.count != b.bytes.count { return a.bytes.count > b.bytes.count }
                return a.bytes.lexicographicallyPrecedes(b.bytes)
            }
    }

    public func destination(for url: URL) -> MessageDestination? {
        guard MessageDestination.isInternal(url) else { return nil }
        return names.first { $0.destination.url == url }?.destination
    }

    public func links(in markup: Markup, piece: Markup.Piece) -> [Link] {
        guard [.words, .heading].contains(piece.look.voice), !names.isEmpty else { return [] }
        // Whole-source boundaries matter: a hidden scalar or an address must
        // not become a boundary just because Markdown split a piece there.
        let bytes = markup.source.bytes
        var found: [Link] = []
        var at = piece.at.lowerBound
        while at < piece.at.upperBound {
            if let name = names.first(where: { name in
                let end = at + name.bytes.count
                return end <= piece.at.upperBound && bytes[at..<end].elementsEqual(name.bytes)
                    && Self.boundary(bytes, at: at, before: true)
                    && Self.boundary(bytes, at: end, before: false)
            }) {
                let end = at + name.bytes.count
                found.append(Link(at: at..<end, label: name.label, destination: name.destination))
                at = end
            } else { at += 1 }
        }
        return found
    }

    private static func boundary(_ bytes: [UInt8], at: Int, before: Bool) -> Bool {
        if before && at == 0 || !before && at == bytes.count { return true }
        let part = before ? bytes[..<at] : bytes[at...]
        let text = String(decoding: part, as: UTF8.self)
        guard let scalar = before ? text.unicodeScalars.last : text.unicodeScalars.first else { return true }
        if scalar.properties.isWhitespace { return true }
        if ",;:!?()[]{}\"'*~".unicodeScalars.contains(scalar) { return true }
        // A final period is punctuation, not the start of a hostname or path.
        if !before, scalar == "." {
            return at + 1 == bytes.count || [UInt8(ascii: " "), 10, 13, 9].contains(bytes[at + 1])
        }
        return false
    }

    private static func hasHidden(_ name: String) -> Bool {
        name.unicodeScalars.contains {
            $0.properties.generalCategory == .format || $0.properties.generalCategory == .control
                || $0.properties.isDefaultIgnorableCodePoint
        }
    }
}
