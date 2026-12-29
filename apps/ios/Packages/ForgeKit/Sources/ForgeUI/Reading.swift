import ForgeText
import SwiftUI

/// A bot's words or yours, read once, and cut into the pieces a list makes
/// one at a time. A long message laid out whole stops the app for as long as
/// that takes.
struct Reading: Equatable {
    /// All of it, also where only its beginning is read.
    let text: String
    let isWriting: Bool
    /// How many characters it has, where that's more than are shown.
    let cutFrom: Int?
    let markup: Markup
    let parts: [MarkdownPart]
    /// The parts of each piece. What's written after them changes none but
    /// the last. A text without a word is one piece with nothing in it.
    let pieces: [Range<Int>]
    /// Whether it's higher than a group of a chat's rows may be.
    let isHigh: Bool
    /// The part the caret stands after.
    let caret: Int?

    /// How high a piece is before the next begins, in lines of text.
    private static let high = 16

    /// `most` is how many characters are shown before the rest is asked for.
    init(_ text: String, isWriting: Bool = false, most: Int = .max) {
        self.text = text
        self.isWriting = isWriting
        // A character is a byte or more, and bytes are counted at once.
        let count = text.utf8.count > most ? text.count : 0
        cutFrom = count > most ? count : nil
        let shown = cutFrom == nil ? text : String(text.prefix(most))
        markup = Markup(marked(shown, .many), isWriting ? .writing : .whole)
        parts = MarkdownPart.all(of: markup)
        // Until a code block has a character it's after the words before it.
        caret = isWriting ? parts.lastIndex { !$0.block.isEmptyFence } : nil
        var (pieces, from, height, all) = ([Range<Int>](), 0, 0, 0)
        for (at, part) in parts.enumerated() {
            if height >= Self.high {
                pieces.append(from..<at)
                (from, height) = (at, 0)
            }
            height += part.leastHeight
            all += part.leastHeight
        }
        self.pieces = pieces + [from..<parts.count]
        isHigh = all > ChatPage.highest
    }

    /// The rest is made of these.
    static func == (one: Reading, other: Reading) -> Bool {
        one.isWriting == other.isWriting && one.cutFrom == other.cutFrom && one.text == other.text
    }

    /// The pieces of a bubble with it in a lazy list: one, unless it's high.
    var bubbles: [Range<Int>] { isHigh ? pieces : [parts.indices] }

    /// How many lines of text high some of its parts are at least.
    func leastHeight(of some: Range<Int>) -> Int {
        parts[some].reduce(0) { $0 + $1.leastHeight }
    }
}

extension MarkdownPart {
    /// How many lines of text high it is at least: no phone has 60
    /// characters in one.
    fileprivate var leastHeight: Int {
        switch block {
        case .line(let line):
            let bytes = (line.pieces.last?.at.upperBound ?? 0) - (line.pieces.first?.at.lowerBound ?? 0)
            return 1 + bytes / 60
        case .fence(let fence): return max(1, min(fence.code.count, CodeBlock.most))
        case .table(let table): return 1 + table.rows.count
        }
    }
}

/// The readings of a screen, each kept until its text changes.
@MainActor
final class Readings {
    private var kept: [String: Reading] = [:]

    func of(_ id: String, _ text: String, isWriting: Bool = false, most: Int = .max) -> Reading {
        if let reading = kept[id], reading.isWriting == isWriting, reading.text == text {
            return reading
        }
        let reading = Reading(text, isWriting: isWriting, most: most)
        kept[id] = reading
        return reading
    }
}

/// A line of a chat, or a piece of one that's long.
struct ChatRow: Identifiable {
    let line: ChatLine
    /// A bot's words, or yours. None in a line of another kind.
    var reading: Reading?
    var piece = 0
    /// Which of the reading's parts it has.
    var parts = 0..<0

    /// The first has the line's own, so that a reply's message takes its
    /// place.
    var id: String { piece == 0 ? line.id : "\(line.id) \(piece)" }
    var isFirst: Bool { piece == 0 }
    var isLast: Bool { parts.upperBound == reading?.parts.count ?? 0 }

    static func all(
        _ lines: [ChatLine], reading: (ChatLine) -> Reading?
    ) -> [ChatRow] {
        lines.flatMap { line in
            guard let reading = reading(line) else { return [ChatRow(line: line)] }
            // Yours is one bubble, however long: it's cut before it's too much.
            let pieces = line.isYours ? [0..<reading.parts.count] : reading.pieces
            return pieces.enumerated().map {
                ChatRow(line: line, reading: reading, piece: $0, parts: $1)
            }
        }
    }

    /// The rows a lazy list has for it. Your bubble is one row, but a high
    /// one in a single view leads SwiftUI's guess of all that isn't laid out
    /// so far astray that it draws nothing where the chat's end should be.
    var pieces: [ChatRow] {
        guard let reading, line.isYours else { return [self] }
        return reading.bubbles.enumerated().map {
            ChatRow(line: line, reading: reading, piece: $0, parts: $1)
        }
    }

    /// How many lines of text high it is at least, with the room under it.
    var leastHeight: Int {
        if let reading { return reading.leastHeight(of: parts) + (isFirst ? 2 : 0) }
        return switch line {
        case .forges(let message): 2 + message.text.utf8.count / 60
        default: 1
        }
    }

    /// Whether it stays what it is when a run ends, or a day.
    fileprivate var isWords: Bool {
        switch line {
        case .yours, .forges, .bots, .writing: true
        case .day, .live, .asks, .ended: false
        }
    }
}

extension ChatLine {
    var isYours: Bool {
        if case .yours = self { true } else { false }
    }
}

extension [ChatRow] {
    /// Where the last rows begin that fill any phone's screen, or all of
    /// them if they don't.
    var opening: Int {
        var high = 0
        for (at, row) in enumerated().reversed() {
            high += row.leastHeight
            if high >= Self.screen, row.isWords { return at }
        }
        return 0
    }

    /// More lines of text than there's room for between the bar and the dock.
    private static var screen: Int { 40 }
}
