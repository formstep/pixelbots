import ForgeText
import SwiftUI

/// Decorative marks travel with their link even across a soft wrap.
private enum NameIcon: AttributedStringKey {
    typealias Value = Bool
    static let name = "pixelbots.nameIcon"
}

/// How the pieces of a line are drawn.
@MainActor
struct Ink {
    let markup: Markup
    let cards: Set<Int>
    let measures: Measures
    let scheme: ColorScheme
    var style = MarkdownStyle.read
    var names: MessageNames?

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
        words.runs[NameIcon.self].compactMap { icon, range in
            icon == true ? nil : String(words[range].characters)
        }.joined().replacing("\u{2060}", with: "")
    }

    /// `trims` drops the space after a list item's marker.
    func words(
        _ pieces: [Markup.Piece], trims: Bool = false, in face: Typeface? = nil
    ) -> AttributedString {
        let face = face ?? style.face
        let targets = targets(in: pieces)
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
            case .words, .heading:
                if let names {
                    let links = names.links(in: markup, piece: piece)
                    var linked = AttributedString()
                    var from = piece.at.lowerBound
                    for link in links {
                        var before = AttributedString(held(markup.text(from..<link.at.lowerBound)))
                        before.mergeAttributes(part.runs.first?.attributes ?? AttributeContainer())
                        linked += before
                        let symbol: Symbol
                        var title = link.label
                        switch link.destination {
                        case .card(let number):
                            symbol = .brief
                            title = "#\(number)"
                        case .bot: symbol = .people
                        case .project: symbol = .projects
                        case .file, .document: symbol = .document
                        }
                        let url = link.destination.url
                        if let glyph = symbol.glyph {
                            var icon = AttributedString(String(glyph) + "\u{202f}")
                            icon.font = measures.icon(symbol.face, face, share: 0.94)
                            icon.baselineOffset = -measures.scale(face).size * 0.12
                            icon.link = url
                            icon.foregroundColor = color(.markLink)
                            icon[NameIcon.self] = true
                            linked += icon
                        }
                        var label = AttributedString(held(title))
                        label.mergeAttributes(part.runs.first?.attributes ?? AttributeContainer())
                        label.font = measures.strong(face)
                        label.link = url
                        label.underlineStyle = .single
                        label.foregroundColor = color(.markLink)
                        linked += label
                        from = link.at.upperBound
                    }
                    if !links.isEmpty {
                        var tail = AttributedString(held(markup.text(from..<piece.at.upperBound)))
                        tail.mergeAttributes(part.runs.first?.attributes ?? AttributeContainer())
                        linked += tail
                        part = linked
                    }
                } else { part = naming(part, in: text, face) }
            case .link:
                part.underlineStyle = .single
                part.foregroundColor = color(.markLink)
                let target = targets[at]
                part.link = target?.url
                if target?.isBare == true { part[Bare.self] = target?.url }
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
        return look.italic && face.leans ? font.italic() : font
    }

    /// Where a link's words point, if Safari can open it.
    private struct Target {
        let url: URL?
        /// Whether they say it themselves, and no address follows them.
        let isBare: Bool
    }

    /// Where each link among `pieces` points, by its place: to the address
    /// after its words, or to its words, if they're that. Never to one
    /// further on, which is another link's.
    private func targets(in pieces: [Markup.Piece]) -> [Int: Target] {
        var targets: [Int: Target] = [:]
        // The pieces of the link being read, whose address is still to come.
        var open: [Int] = []
        var end = 0
        for (at, piece) in pieces.enumerated() {
            // The bracket a link opens with is in none of its pieces.
            if end < piece.at.lowerBound, markup.text(end..<piece.at.lowerBound).contains("[") {
                open = []
            }
            end = piece.at.upperBound
            switch piece.look.voice {
            case .link:
                targets[at] = Target(url: Self.web(markup.text(piece.at)), isBare: true)
                open.append(at)
            // A picture in the link's words has its own before the link's.
            case .address where !isPictures(at, in: pieces):
                let url = Self.web(String(markup.text(piece.at).dropFirst().dropLast()))
                for link in open { targets[link] = Target(url: url, isBare: false) }
                open = []
            default: break
            }
        }
        return targets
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
