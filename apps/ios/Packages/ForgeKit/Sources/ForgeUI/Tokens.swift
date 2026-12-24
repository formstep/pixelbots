import SwiftUI

// The text styles, spaces and shapes of apps/ios/DESIGN.md, by its names. A
// view takes a number from here and never has one of its own.

/// The system's text styles in DESIGN.md's weights.
enum Typeface {
    static let title3 = Font.title3.weight(.semibold)
    static let headline = Font.headline
    static let body = Font.body
    static let subheadline = Font.subheadline
    static let footnote = Font.footnote
    /// A text button's.
    static let textButton = Font.subheadline.weight(.semibold)

    /// The face of a spark, in the terminal's cell.
    static func spark(_ size: CGFloat, bold: Bool = true) -> Font {
        .custom(bold ? "Menlo-Bold" : "Menlo-Regular", fixedSize: size)
    }
}

enum Space {
    static let xs: CGFloat = 4
    static let s: CGFloat = 8
    static let m: CGFloat = 12
    static let l: CGFloat = 16
    static let xl: CGFloat = 20
    static let xxl: CGFloat = 24
    static let xxxl: CGFloat = 32
    /// The one left and right edge of every screen.
    static let margin: CGFloat = 20
    /// The least a thing you tap measures.
    static let tap: CGFloat = 44
    /// The least height of a button and of a choice.
    static let control: CGFloat = 50
    /// The least height of a row with two lines.
    static let row: CGFloat = 60
    static let hair: CGFloat = 0.5
}

/// What grows with the text, as the stylesheet has it at Large, xxxLarge,
/// AX3 and AX5; a size between two of them is between their numbers.
struct Measures {
    /// The column of a row's avatar or symbol.
    let lead: CGFloat
    /// The character of an avatar.
    let leadSize: CGFloat
    /// The height of a line of Body, which a row's lead is centered on.
    let line: CGFloat
    /// The size and the line of Subheadline, for a spark within one.
    let subSize: CGFloat
    let subLine: CGFloat

    init(_ size: DynamicTypeSize) {
        let sizes = DynamicTypeSize.allCases
        let at = sizes.firstIndex(of: size) ?? 0
        let known: [DynamicTypeSize] = [.large, .xxxLarge, .accessibility3, .accessibility5]
        let places = known.map { sizes.firstIndex(of: $0) ?? 0 }
        let between = { (numbers: [CGFloat]) -> CGFloat in
            guard let next = places.firstIndex(where: { $0 >= at }) else { return numbers[3] }
            guard next > 0 else { return numbers[0] }
            let share = CGFloat(at - places[next - 1]) / CGFloat(places[next] - places[next - 1])
            return (numbers[next - 1] + share * (numbers[next] - numbers[next - 1])).rounded()
        }
        lead = between([48, 52, 64, 74])
        leadSize = between([40, 43, 53, 61])
        line = between([22, 29, 48, 62])
        subSize = between([15, 21, 36, 49])
        subLine = between([20, 28, 43, 58])
    }
}

extension EnvironmentValues {
    var measures: Measures {
        Measures(dynamicTypeSize)
    }
}
