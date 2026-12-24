import ForgeText
import SwiftUI

/// A row's second line: parts joined with ` · `.
struct SecondLine: Hashable {
    enum Part: Hashable {
        case words(String)
        case status(Standing)
        /// A bot's name with its spark before it.
        case bot(String, Look?)
    }

    var parts: [Part]

    init(_ parts: Part?...) {
        self.parts = parts.compactMap(\.self)
    }

    /// As it's read aloud: a status by its word, a spark not at all.
    var spoken: String {
        parts.map { part in
            switch part {
            case .words(let words): words
            case .status(let standing): standing.word
            case .bot(let bot, _): inALine(bot)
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
            .font(Typeface.subheadline)
            .lineHeight(.exact(points: measures.subLine))
            .foregroundStyle(Paint.muted)
    }

    private var text: Text {
        let texts = line.parts.map(text)
        guard let first = texts.first else { return Text(verbatim: "") }
        return texts.dropFirst().reduce(first) { Text("\($0) · \($1)") }
    }

    private func text(_ part: SecondLine.Part) -> Text {
        switch part {
        case .words(let words): Text(verbatim: words)
        case .status(let standing): Text.status(standing)
        case .bot(let bot, let look):
            Text("\(Text.spark(look, measures))\(Text(verbatim: inALine(bot)))")
        }
    }
}

extension Text {
    /// A mark and a word, or for a word the app doesn't know the word alone.
    static func status(_ standing: Standing) -> Text {
        let word = Text(verbatim: standing.word)
        guard let mark = standing.mark else {
            return word.foregroundStyle(Paint(standing.tone))
        }
        let symbol = Symbol(mark)
        let image = Text(symbol.image).font(Typeface.subheadline.scaled(by: symbol.share))
        return Text("\(image) \(word)").foregroundStyle(Paint(standing.tone))
    }
}
