// A port of forge_core::text (crates/forge-core/src/text.rs). Its fixture,
// crates/forge-core/tests/phone/marked.json, keeps the two the same. What
// you read must be what the bot wrote, so nothing hidden is dropped: it's
// marked. This changes only with a test for what it marks (AGENTS.md).

/// Whether a text may break lines.
public enum Lines: Sendable {
    /// One line: a line end or a tab in it is marked.
    case one
    case many
}

/// `text` with a mark for each character you wouldn't see, in its place:
/// `␛` for an escape, `⟨U+202E⟩` for one that hides or turns text.
public func marked(_ text: String, _ lines: Lines) -> String {
    // By scalars: Swift takes `\r\n`, or an emoji and what follows, as one
    // character.
    let scalars = Array(text.unicodeScalars)
    var out = String.UnicodeScalarView()
    var before: Unicode.Scalar?
    for (at, scalar) in scalars.enumerated() {
        let next = at + 1 < scalars.count ? scalars[at + 1] : nil
        if isSeen(scalar, before: next, lines) || stylesEmoji(scalar, after: before) {
            out.append(scalar)
            before = scalar
            continue
        }
        before = nil
        switch scalar.value {
        // Unicode draws a picture of each of these.
        case 0...0x1F: out.append(Unicode.Scalar(0x2400 + scalar.value)!)
        case 0x7F: out.append("\u{2421}")
        case let code:
            let hex = String(code, radix: 16, uppercase: true)
            let padded = String(repeating: "0", count: max(0, 4 - hex.count)) + hex
            out.append(contentsOf: "⟨U+\(padded)⟩".unicodeScalars)
        }
    }
    return String(out)
}

/// `text` in a line of a list: marked, with one space for each run of
/// blanks, so that none pushes what follows out of sight.
public func inALine(_ text: String) -> String {
    var out = String.UnicodeScalarView()
    for scalar in marked(text, .one).unicodeScalars {
        // A braille pattern with no dots is as blank as a space.
        if !(scalar.properties.isWhitespace || scalar == "\u{2800}") {
            out.append(scalar)
        } else if out.last != " " {
            out.append(" ")
        }
    }
    return String(out)
}

/// Prose of several lines in a line of a list: a line break in it is a
/// space, as where a paragraph wraps, and what hides is marked.
public func flowing(_ text: String) -> String {
    let words = text.unicodeScalars.split { ["\n", "\r", "\t", " "].contains($0) }
    return inALine(words.map { String($0) }.joined(separator: " "))
}

/// A command as it's drawn whole: its words, and apart from them each mark
/// for something hidden, so that none passes for what the bot wrote. A new
/// line begins after the mark of one.
public func markedApart(_ text: String) -> [(text: String, isMark: Bool)] {
    var parts: [(text: String, isMark: Bool)] = []
    // What's drawn before it: an emoji's style belongs to the emoji.
    var before = String.UnicodeScalarView()
    for scalar in text.unicodeScalars {
        let shown = marked(String(before) + String(scalar), .one).unicodeScalars
            .dropFirst(before.count)
        let isMark = Array(shown) != [scalar]
        var said = String(String.UnicodeScalarView(shown))
        if scalar == "\n" { said += "\n" }
        if !isMark, let last = parts.last, !last.isMark {
            parts[parts.count - 1].text += said
        } else {
            parts.append((said, isMark))
        }
        if isMark || scalar != "\u{FE0F}" { before.removeAll() }
        if !isMark { before.append(scalar) }
    }
    return parts
}

private func isSeen(
    _ scalar: Unicode.Scalar, before next: Unicode.Scalar?, _ lines: Lines
) -> Bool {
    let endsLine = scalar == "\n" || scalar == "\r" && next == "\n"
    if lines == .many, endsLine || scalar == "\t" {
        return true
    }
    return !(scalar.properties.generalCategory == .control || hides(scalar))
}

/// Whether a scalar only asks for the one before it to be drawn as an emoji.
private func stylesEmoji(_ scalar: Unicode.Scalar, after before: Unicode.Scalar?) -> Bool {
    guard scalar == "\u{FE0F}", let before else { return false }
    return switch before.value {
    case 0x2190...0x23FF, 0x24C2, 0x25AA...0x27BF, 0x2900...0x2BFF, 0x1F000...0x1FAFF: true
    default: false
    }
}

/// Whether a scalar is drawn as nothing or reorders the text around it.
private func hides(_ scalar: Unicode.Scalar) -> Bool {
    switch scalar.value {
    case 0x00AD, 0x034F, 0x061C, 0x115F...0x1160, 0x17B4...0x17B5, 0x180B...0x180F,
        0x200B...0x200F, 0x2028...0x202E, 0x2060...0x206F, 0x3164, 0xFE00...0xFE0F, 0xFEFF,
        0xFFA0, 0xFFF0...0xFFFB, 0x13430...0x13442, 0x16FE4, 0x1BCA0...0x1BCA3, 0x1D159,
        0x1D173...0x1D17A, 0xE0000...0xE0FFF:
        true
    default: false
    }
}
