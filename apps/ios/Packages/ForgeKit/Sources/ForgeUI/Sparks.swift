import CoreText
import ForgeText
import SwiftUI

/// A bot's spark in a list: the terminal's character in one cell. It says
/// who; what the bot does is the second line's to say.
struct Spark: Hashable {
    /// None for a bot the factory no longer has.
    var look: Look?
    /// Whether its bot is known to work now.
    var works = false

    private static let gone: Character = "·"
    /// How long each frame of the spin stands, as in the terminal.
    static let frame: TimeInterval = 0.22

    /// Whether it spins: a turning spark says "now", so it stands still for
    /// a bot that doesn't work, and with Reduce Motion.
    func spins(isStill: Bool) -> Bool {
        works && look != nil && !isStill
    }

    func shown(at date: Date, isStill: Bool) -> Character {
        guard spins(isStill: isStill) else { return look?.center ?? Self.gone }
        let frames = Int(date.timeIntervalSinceReferenceDate / Self.frame)
        return Sparks.spin[frames % Sparks.spin.count]
    }

    var paint: Paint {
        look.map { Paint($0.hue) } ?? .muted
    }
}

extension Text {
    /// A bot's spark in running text. It stands still. It's a picture as high
    /// as the words: Menlo's own line would push the lines apart.
    @MainActor
    static func spark(_ look: Look?, _ measures: Measures, in face: Typeface) -> Text {
        let spark = Spark(look: look)
        let size = measures.scale(face).size
        let shape = outline(of: spark.shown(at: .now, isStill: true), Measures.menlo(beside: size))
        let middle = CGAffineTransform(
            translationX: size / 2 - shape.boundingRect.midX,
            y: size / 2 - shape.boundingRect.midY)
        let image = Image(size: CGSize(width: size, height: size)) { context in
            context.fill(shape.applying(middle), with: .foreground)
        }
        .renderingMode(.template)
        return Text(image)
            .baselineOffset(-size * Fixed.sparkDrop)
            .foregroundStyle(spark.paint)
    }

    /// The shape of a character, whichever font has it.
    private static func outline(of character: Character, _ font: CTFont) -> Path {
        let words = String(character) as CFString
        let its = CTFontCreateForString(font, words, CFRange(location: 0, length: 1))
        var units = Array(String(character).utf16)
        var glyphs = [CGGlyph](repeating: 0, count: units.count)
        CTFontGetGlyphsForCharacters(its, &units, &glyphs, units.count)
        // A font's y goes up.
        var turned = CGAffineTransform(scaleX: 1, y: -1)
        return CTFontCreatePathForGlyph(its, glyphs[0], &turned).map(Path.init) ?? Path()
    }
}

/// VoiceOver passes over it: the row says who.
struct SparkView: View {
    let spark: Spark

    @Environment(\.accessibilityReduceMotion) private var isStill

    var body: some View {
        if spark.spins(isStill: isStill) {
            TimelineView(.periodic(from: .now, by: Spark.frame)) { timeline in
                cell(at: timeline.date)
            }
        } else {
            cell(at: .now)
        }
    }

    private func cell(at date: Date) -> some View {
        Cell(character: spark.shown(at: date, isStill: isStill), paint: spark.paint)
    }
}

/// A project's lead: `#` in the sparks' face, smaller and not bold.
struct ProjectLead: View {
    private static let share: CGFloat = 0.6

    var body: some View {
        Cell(character: "#", paint: .muted, share: Self.share, isBold: false)
    }
}

/// One character, as wide as every other whatever it is, so names line up.
private struct Cell: View {
    let character: Character
    let paint: Paint
    var share: CGFloat = 1
    var isBold = true

    @Environment(\.measures) private var measures

    var body: some View {
        Text(verbatim: String(character))
            .font(measures.spark(share, isBold: isBold))
            .foregroundStyle(paint)
            .fixedSize()
            .frame(width: measures.lead, height: measures.line)
            .accessibilityHidden(true)
    }
}
