import ForgeText
import SwiftUI

/// Inline images have no extra line or hit target. They share the link's
/// layout mark, leaving Copy and the VoiceOver label free of font glyphs.
@MainActor
struct MessageMarks {
    let names: MessageNames?
    let looks: Looks
    let measures: Measures
    let face: Typeface
    let scheme: ColorScheme

    func icon(for url: URL) -> Text? {
        guard let destination = names?.destination(for: url) else { return nil }
        switch destination {
        case .bot(let id):
            guard let look = looks[id] else { return nil }
            return Text.face(look, measures, in: face).accessibilityLabel(Text(verbatim: ""))
        case .card: return badge(.brief)
        case .project: return badge(.projects)
        case .document, .file: return badge(.document)
        }
    }

    private func badge(_ symbol: Symbol) -> Text {
        let size = measures.scale(face).size
        let side = (size * 1.12).rounded()
        let color = Paint.markLink.color(scheme)
        let glyph = symbol.drawn((side * 0.72).rounded()).foregroundStyle(color)
        let image = Image(size: CGSize(width: side, height: side)) { context in
            let frame = CGRect(x: 0, y: 0, width: side, height: side)
            context.fill(Path(ellipseIn: frame), with: .color(color.opacity(0.18)))
            context.draw(glyph, at: CGPoint(x: frame.midX, y: frame.midY))
        }
        return Text(image).baselineOffset(-Fixed.faceDrop(side, beside: size))
            .accessibilityLabel(Text(verbatim: ""))
    }
}
