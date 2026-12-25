/// A text by its UTF-8 bytes. The Mac's reader says where each piece is in
/// bytes, and so does its port: `Range<Int>` is always one of these.
struct Source: Hashable, Sendable {
    let bytes: [UInt8]

    init(_ text: String) {
        bytes = Array(text.utf8)
    }

    var all: Range<Int> { 0..<bytes.count }

    func text(_ at: Range<Int>) -> String {
        String(decoding: bytes[at], as: UTF8.self)
    }

    func byte(_ at: Int, before end: Int) -> UInt8? {
        at < end ? bytes[at] : nil
    }

    /// The character that starts at the first of `at`, and its length.
    func first(_ at: Range<Int>) -> (scalar: Unicode.Scalar, length: Int)? {
        guard let lead = at.first.map({ bytes[$0] }) else { return nil }
        let length = lead < 0x80 ? 1 : lead < 0xE0 ? 2 : lead < 0xF0 ? 3 : 4
        let end = min(at.lowerBound + length, at.upperBound)
        let scalar = text(at.lowerBound..<end).unicodeScalars.first
        return scalar.map { ($0, end - at.lowerBound) }
    }

    /// The character right before the end of `at`.
    func last(_ at: Range<Int>) -> (scalar: Unicode.Scalar, length: Int)? {
        guard !at.isEmpty else { return nil }
        var start = at.upperBound - 1
        while start > at.lowerBound, bytes[start] & 0xC0 == 0x80 { start -= 1 }
        return first(start..<at.upperBound)
    }

    func starts(_ at: Range<Int>, with mark: String) -> Bool {
        bytes[at].starts(with: mark.utf8)
    }

    func ends(_ at: Range<Int>, with mark: String) -> Bool {
        bytes[at].reversed().starts(with: mark.utf8.reversed())
    }

    /// Where `mark` first starts in `at`.
    func find(_ mark: String, in at: Range<Int>) -> Int? {
        let mark = Array(mark.utf8)
        guard at.count >= mark.count else { return nil }
        return (at.lowerBound...(at.upperBound - mark.count)).first { start in
            bytes[start] == mark[0] && bytes[start..<at.upperBound].starts(with: mark)
        }
    }

    /// Where it last ends; 0 if it isn't in `at`.
    func lastEnd(of mark: String, in at: Range<Int>) -> Int {
        let mark = Array(mark.utf8)
        guard at.count >= mark.count else { return 0 }
        let found = (at.lowerBound...(at.upperBound - mark.count)).last { start in
            bytes[start] == mark[0] && bytes[start..<at.upperBound].starts(with: mark)
        }
        return found.map { $0 + mark.count } ?? 0
    }

    /// How many bytes `at` starts with that are so.
    func count(_ at: Range<Int>, while isSo: (UInt8) -> Bool) -> Int {
        bytes[at].prefix(while: isSo).count
    }

    func isBlank(_ at: Range<Int>) -> Bool {
        trimmed(at).isEmpty
    }

    func trimmedStart(_ at: Range<Int>) -> Range<Int> {
        var start = at.lowerBound
        while let next = first(start..<at.upperBound), next.scalar.properties.isWhitespace {
            start += next.length
        }
        return start..<at.upperBound
    }

    func trimmedEnd(_ at: Range<Int>) -> Range<Int> {
        var end = at.upperBound
        while let before = last(at.lowerBound..<end), before.scalar.properties.isWhitespace {
            end -= before.length
        }
        return at.lowerBound..<end
    }

    func trimmed(_ at: Range<Int>) -> Range<Int> {
        trimmedEnd(trimmedStart(at))
    }

    /// The blanks a line starts with: their bytes, and the columns they
    /// take.
    func indentation(_ at: Range<Int>) -> (blanks: Int, columns: Int) {
        let blanks = bytes[at].prefix { $0 == Ascii.space || $0 == Ascii.tab }
        let columns = blanks.reduce(0) { $0 + ($1 == Ascii.tab ? Self.tab : 1) }
        return (blanks.count, columns)
    }

    /// The columns a tab that starts a line takes.
    private static let tab = 4

    /// Where each line is, without its line break.
    var lines: [Range<Int>] {
        var lines: [Range<Int>] = []
        var from = 0
        for (at, byte) in bytes.enumerated() where byte == Ascii.newline {
            lines.append(from..<at)
            from = at + 1
        }
        return lines + [from..<bytes.count]
    }
}

enum Ascii {
    static let tab = UInt8(ascii: "\t")
    static let newline = UInt8(ascii: "\n")
    static let space = UInt8(ascii: " ")

    static func isDigit(_ byte: UInt8) -> Bool {
        (UInt8(ascii: "0")...UInt8(ascii: "9")).contains(byte)
    }

    static func isLetter(_ byte: UInt8) -> Bool {
        (UInt8(ascii: "a")...UInt8(ascii: "z")).contains(byte | 0x20)
    }

    static func isPunctuation(_ byte: UInt8) -> Bool {
        (0x21...0x7E).contains(byte) && !isDigit(byte) && !isLetter(byte)
    }
}

extension Unicode.Scalar {
    /// As Rust's `char::is_alphanumeric`.
    var isWordly: Bool {
        if properties.isAlphabetic { return true }
        return switch properties.generalCategory {
        case .decimalNumber, .letterNumber, .otherNumber: true
        default: false
        }
    }
}
