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
        let label: String
        let destination: MessageDestination
    }
    /// Shared prefixes let a line skip hundreds of unrelated names per byte.
    private struct Node: Equatable, Sendable {
        var next: [UInt8: Int] = [:]
        var name: Name?
    }

    private let index: [Node]
    private let destinations: [URL: MessageDestination]

    public init(projects: [String] = [], cards: [Int: String] = [:], bots: [String] = [],
                files: [String: MessageDestination] = [:]) {
        var all: [(String, String, MessageDestination)] = []
        for name in projects {
            all += [(name, name, .project(name)), ("#" + name, name, .project(name))]
        }
        all += cards.map { ("#\($0.key)", $0.value, .card($0.key)) }
        all += bots.map { ("@" + $0, "@" + $0, .bot($0)) }
        all += files.map { ($0.key, $0.key, $0.value) }
        var nodes = [Node()]
        var urls: [URL: MessageDestination] = [:]
        for (text, label, destination) in all where !text.isEmpty && !Self.hasHidden(text) && !Self.hasHidden(label) {
            var node = 0
            for byte in text.utf8 {
                if let existing = nodes[node].next[byte] {
                    node = existing
                } else {
                    let child = nodes.count
                    nodes[node].next[byte] = child
                    nodes.append(Node())
                    node = child
                }
            }
            if nodes[node].name == nil { nodes[node].name = Name(label: label, destination: destination) }
            urls[destination.url] = destination
        }
        index = nodes
        destinations = urls
    }

    public func destination(for url: URL) -> MessageDestination? {
        guard MessageDestination.isInternal(url) else { return nil }
        return destinations[url]
    }

    public func links(in markup: Markup, piece: Markup.Piece) -> [Link] {
        guard [.words, .heading].contains(piece.look.voice), index.count > 1 else { return [] }
        // Whole-source boundaries matter: a hidden scalar or an address must
        // not become a boundary just because Markdown split a piece there.
        let bytes = markup.source.bytes
        var found: [Link] = []
        var at = piece.at.lowerBound
        while at < piece.at.upperBound {
            guard var node = index[0].next[bytes[at]],
                Self.boundary(markup.source, at: at, before: true)
            else { at += 1; continue }
            // The longest complete name wins, including names with spaces.
            var match: Link?
            var end = at + 1
            while true {
                if let name = index[node].name, Self.boundary(markup.source, at: end, before: false) {
                    match = Link(at: at..<end, label: name.label, destination: name.destination)
                }
                guard end < piece.at.upperBound, let child = index[node].next[bytes[end]] else { break }
                node = child
                end += 1
            }
            if let match {
                found.append(match)
                at = match.at.upperBound
            } else { at += 1 }
        }
        return found
    }

    private static func boundary(_ source: Source, at: Int, before: Bool) -> Bool {
        let bytes = source.bytes
        let neighbor = before ? source.last(0..<at) : source.first(at..<bytes.count)
        guard let scalar = neighbor?.scalar else { return true }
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
