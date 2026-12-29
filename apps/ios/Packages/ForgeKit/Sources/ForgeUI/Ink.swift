import ForgeText
import SwiftUI

/// How the pieces of a line are drawn.
@MainActor
struct Ink {
    let markup: Markup
    let cards: Set<Int>
    let measures: Measures
    let scheme: ColorScheme
    var style = MarkdownStyle.read

    /// What a tap on a card's number opens, as an address.
    private nonisolated static let card = "forge-card"

    /// The card an address made here is of.
    nonisolated static func card(of url: URL) -> Int? {
        url.scheme == card ? Int(url.absoluteString.dropFirst(card.count + 1)) : nil
    }

    private func color(_ paint: Paint) -> Color { paint.color(scheme) }

    /// A line's, without the marker that hangs before them.
    func words(of line: Markup.Line) -> AttributedString {
        words(Array(line.words(in: markup)), trims: line.isItem)
    }

    /// The same, as they're read aloud.
    func spoken(_ words: AttributedString) -> String {
        String(words.characters).replacing("\u{2060}", with: "")
    }

    /// `trims` drops the space after a list item's marker.
    func words(
        _ pieces: [Markup.Piece], trims: Bool = false, in face: Typeface? = nil
    ) -> AttributedString {
        let face = face ?? style.face
        var out = AttributedString()
        for (at, piece) in pieces.enumerated() {
            var text = markup.text(piece.at)
            if trims, at == 0 { text = String(text.drop { $0 == " " }) }
            switch piece.look.voice {
            case .blank: text = " "
            case .picture: text = "picture "
            case .lineBreak: text = "\n"
            default: break
            }
            // The marks around code and struck words are seen by how those
            // look.
            if piece.look.voice == .ticks || text == "~~" { continue }
            var part = AttributedString(held(text))
            part.font = font(face, piece.look)
            if piece.look.struck { part.strikethroughStyle = .single }
            switch piece.look.voice {
            case .words, .heading: part = naming(part, in: text, face)
            case .link:
                part.underlineStyle = .single
                part.foregroundColor = color(.markLink)
                let (url, isBare) = address(of: at, in: pieces)
                part.link = url
                if isBare { part[Bare.self] = url }
            case .code:
                part.font = measures.mono(face, share: Fixed.codeShare)
                part.backgroundColor = color(style.code)
            case .address where isPictures(at, in: pieces): part = opening(part)
            case .marker, .mark, .address, .picture: part.foregroundColor = color(.muted)
            case .blank, .ticks, .lineBreak: break
            }
            out += part
        }
        return out
    }

    /// The sans has no italic here, so a table's words stand upright.
    private func font(_ face: Typeface, _ look: Markup.Look) -> Font {
        let font = look.bold ? measures.strong(face) : measures.font(face)
        return look.italic && face.isSerif ? font.italic() : font
    }

    /// Where the link that `at` is of points, if Safari can open it: to the
    /// address right after its words, or to its words, if they're that: then
    /// it's bare. Never to one further on, which is another link's.
    private func address(of at: Int, in pieces: [Markup.Piece]) -> (URL?, isBare: Bool) {
        // A picture in the link's words has its own address right after its
        // words, before the link's.
        var pictures = isPictures(at, in: pieces) ? 1 : 0
        var hasPicture = pictures > 0
        let own = Self.web(markup.text(pieces[at].at))
        var its: Markup.Piece?
        var next = at + 1
        while next < pieces.count, its == nil {
            switch pieces[next].look.voice {
            case .link, .code, .ticks, .mark: break
            case .picture: (pictures, hasPicture) = (pictures + 1, true)
            // The reader has a link's words after a picture as plain ones.
            case .words where hasPicture && own == nil: break
            case .blank where next + 1 < pieces.count && pieces[next + 1].look.voice == .address:
                next += 1
                if pictures == 0 { its = pieces[next] } else { pictures -= 1 }
            default: next = pieces.count
            }
            next += 1
        }
        guard let its else { return (own, true) }
        return (Self.web(String(markup.text(its.at).dropFirst().dropLast())), false)
    }

    private static func web(_ address: String) -> URL? {
        let url = URL(string: address)
        return ["https", "http"].contains(url?.scheme?.lowercased() ?? "") ? url : nil
    }

    /// Whether the address at `at` is a picture's: that's where it opens.
    private func isPictures(_ at: Int, in pieces: [Markup.Piece]) -> Bool {
        let before = pieces[..<at].last { [.address, .picture].contains($0.look.voice) }
        return before?.look.voice == .picture
    }

    /// A picture's address, in its parentheses. Nothing is loaded from it.
    private func opening(_ part: AttributedString) -> AttributedString {
        var part = part
        part.foregroundColor = color(.muted)
        guard part.characters.count > 2, let url = Self.web(
            String(part.characters.dropFirst().dropLast()).replacing("\u{2060}", with: ""))
        else { return part }
        let ends = part.characters
        let its = ends.index(after: ends.startIndex)..<ends.index(before: ends.endIndex)
        part[its].link = url
        part[its][Bare.self] = url
        part[its].underlineStyle = .single
        part[its].foregroundColor = color(.markLink)
        return part
    }

    /// The cards it names open, and in your words a bot's name stands out.
    private func naming(
        _ part: AttributedString, in text: String, _ face: Typeface
    ) -> AttributedString {
        var part = part
        if !style.bots.isEmpty {
            for found in held(text).matches(of: /(?:^|[\s(])(@([\w-]+))/)
            where style.bots.contains(String(found.2)) {
                guard let range = part.range(of: found.1, from: found.range) else { continue }
                part[range].font = measures.strong(face)
            }
        }
        guard text.contains("#") else { return part }
        for found in held(text).matches(of: /(?:^|[^\w&\/])(#([0-9]+))\b/) {
            guard let number = Int(found.2), cards.contains(number),
                let range = part.range(of: found.1, from: found.range)
            else { continue }
            part[range].link = URL(string: "\(Self.card):\(number)")
            part[range].underlineStyle = .single
            part[range].foregroundColor = color(.markLink)
        }
        return part
    }
}

extension AttributedString {
    /// Where `found` stands, which was found at `at` of the same text.
    fileprivate func range(
        of found: Substring, from at: Range<String.Index>
    ) -> Range<AttributedString.Index>? {
        let from = AttributedString.Index(at.lowerBound, within: self)
        return from.flatMap { self[$0...].range(of: String(found)) }
    }
}
