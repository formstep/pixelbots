import ForgeText
import SwiftUI

/// A row's second line: parts joined with ` · `.
struct SecondLine: Hashable {
    /// What a bot works on, first on the line and before its state. It gives
    /// way with "…": the state never does.
    struct What: Hashable {
        var card: Int?
        var title: String?
    }

    enum Part: Hashable {
        case words(String)
        case card(Int)
        case status(Standing)
    }

    var what: What?
    var parts: [Part]

    init(_ parts: Part?..., what: What? = nil) {
        self.parts = parts.compactMap(\.self)
        self.what = what
    }

    var saysWorking: Bool { parts.contains(.status(.working)) }

    /// As it's read aloud: a status by its word.
    var spoken: String {
        let parts = parts.map { part in
            switch part {
            case .words(let words): words
            case .card(let number): "#\(number)"
            case .status(let standing): standing.word
            }
        }
        return ([what?.card.map { "card \($0)" }, what?.title].compactMap(\.self) + parts)
            .joined(separator: ", ")
    }
}

struct SecondLineView: View {
    let line: SecondLine

    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var size
    @Environment(\.isDesk) private var isDesk

    var body: some View {
        Group {
            if let what = line.what, !size.isAccessibilitySize {
                HStack(spacing: 0) {
                    self.what(what)
                        .lineLimit(1)
                    Text(" · \(text)")
                        .fixedSize()
                }
                .accessibilityElement(children: .ignore)
            } else if let what = line.what {
                Text("\(self.what(what)) · \(text)")
            } else {
                text
            }
        }
        .type(.subheadline)
        .foregroundStyle(Paint.muted)
        .livingMarks(line.saysWorking)
        // A mark is a character of the icons' font, which has no name to
        // read: the line is read by its words.
        .accessibilityLabel(Text(verbatim: line.spoken))
    }

    /// A phone says a card by its title, and by its number only without one.
    private func what(_ what: SecondLine.What) -> Text {
        let number = what.card.flatMap { isDesk || what.title == nil ? "#\($0)" : nil }
        let words = [number, what.title].compactMap(\.self)
        return Text(verbatim: held(words.joined(separator: " ")))
    }

    private var text: Text {
        let texts = line.parts.map(text)
        guard let first = texts.first else { return Text(verbatim: "") }
        return texts.dropFirst().reduce(first) { Text("\($0) · \($1)") }
    }

    private func text(_ part: SecondLine.Part) -> Text {
        switch part {
        case .words(let words): Text(verbatim: held(words))
        case .card(let number): Text.cardNumber(number).foregroundStyle(Paint.text)
        case .status(let standing): Text.status(standing, measures)
        }
    }
}

extension Text {
    /// A mark and a word, or for a word the app doesn't know the word alone.
    /// Only the mark has the state's color. A line never breaks between the
    /// mark and the first word, nor inside "needs you".
    static func status(
        _ standing: Standing, _ measures: Measures, in face: Typeface = .subheadline
    ) -> Text {
        let isWhole = standing == .asksYou
        let said = isWhole ? standing.word.replacing(" ", with: "\u{A0}") : standing.word
        let word = Text(verbatim: said).foregroundStyle(Paint(wordOf: standing.tone))
        guard let mark = standing.mark else { return word }
        let symbol = Symbol(mark)
        let image = symbol.drawn(marking: face, measures)
            .foregroundStyle(Paint(markOf: standing))
        // The font's icons have room of their own at their sides.
        let gap = Text(verbatim: "\u{A0}").kerning(symbol.pixels == nil ? 0 : Pixel.afterMark)
        return Text("\(image)\(gap)\(word)")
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
