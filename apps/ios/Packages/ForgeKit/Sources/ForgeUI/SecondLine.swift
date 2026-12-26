import ForgeText
import SwiftUI

/// A row's second line: parts joined with ` · `.
struct SecondLine: Hashable {
    enum Part: Hashable {
        case words(String)
        case status(Standing)
    }

    var parts: [Part]

    init(_ parts: Part?...) {
        self.parts = parts.compactMap(\.self)
    }

    /// As it's read aloud: a status by its word.
    var spoken: String {
        parts.map { part in
            switch part {
            case .words(let words): words
            case .status(let standing): standing.word
            }
        }
        .joined(separator: ", ")
    }
}

struct SecondLineView: View {
    let line: SecondLine

    @Environment(\.measures) private var measures

    var body: some View {
        text
            .type(.subheadline)
            .foregroundStyle(Paint.muted)
            // A mark is a character of the icons' font, which has no name
            // to read: the line is read by its words.
            .accessibilityLabel(Text(verbatim: line.spoken))
    }

    private var text: Text {
        let texts = line.parts.map(text)
        guard let first = texts.first else { return Text(verbatim: "") }
        return texts.dropFirst().reduce(first) { Text("\($0) · \($1)") }
    }

    private func text(_ part: SecondLine.Part) -> Text {
        switch part {
        case .words(let words): Text(verbatim: held(words))
        case .status(let standing): Text.status(standing, measures)
        }
    }
}

extension Text {
    /// A mark and a word, or for a word the app doesn't know the word alone.
    /// Only the mark has the state's color. A line never breaks between the
    /// mark and the first word, nor inside "asks you".
    static func status(
        _ standing: Standing, _ measures: Measures, in face: Typeface = .subheadline
    ) -> Text {
        let isWhole = standing.word == "asks you"
        let said = isWhole ? standing.word.replacing(" ", with: "\u{A0}") : standing.word
        let word = Text(verbatim: said).foregroundStyle(Paint(wordOf: standing.tone))
        guard let mark = standing.mark else { return word }
        let symbol = Symbol(mark)
        let image = symbol.drawn(marking: face, measures)
            .foregroundStyle(Paint(markOf: standing))
        return Text("\(image)\u{A0}\(word)")
    }
}

/// `line` with each slash that starts a word held to what follows it, so
/// that `/export` never breaks after its slash. What holds it is drawn as
/// nothing and put in here, after `marked`, and only where a line is drawn.
func held(_ line: String) -> String {
    let holds: Unicode.Scalar = "\u{2060}"
    var out = String.UnicodeScalarView()
    var starts = true
    for scalar in line.unicodeScalars {
        out.append(scalar)
        if starts, scalar == "/" {
            out.append(holds)
        }
        starts = scalar.properties.isWhitespace || scalar == "("
    }
    return String(out)
}
