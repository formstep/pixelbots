import SwiftUI

// The text styles, spaces and shapes of apps/ios/DESIGN.md, by its names. A
// view takes a number from here and never has one of its own. Tests hold them
// to that file's tables and to the mockups' stylesheet.

/// The system's text styles in DESIGN.md's weights.
enum Typeface: CaseIterable {
    /// A page's name.
    case title2
    /// Whose page it is, after its name.
    case title2Regular
    case headline
    case body
    case subheadline
    /// A text button's.
    case subheadlineSemibold

    fileprivate var style: Font.TextStyle {
        switch self {
        case .title2, .title2Regular: .title2
        case .headline: .headline
        case .body: .body
        case .subheadline, .subheadlineSemibold: .subheadline
        }
    }

    fileprivate var weight: Font.Weight {
        switch self {
        case .title2: .bold
        case .headline, .subheadlineSemibold: .semibold
        case .title2Regular, .body, .subheadline: .regular
        }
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
    static let hair: CGFloat = 0.5
}

/// How round a thing's corners are.
enum Corner {
    static let box: CGFloat = 12
    static let picture: CGFloat = 14
    static let bubble: CGFloat = 20
    static let field: CGFloat = 28
}

/// What has a size of its own and doesn't grow with the text.
enum Fixed {
    /// Something new in a chat.
    static let unread: CGFloat = 8
    /// Asks wait in a factory that isn't shown.
    static let elsewhere: CGFloat = 6
    static let meter: CGFloat = 6
    /// The prompt's height with one line.
    static let prompt: CGFloat = 56
    /// Over and under the prompt's words.
    static let promptWords: CGFloat = 11
    /// The disc of a button in the prompt, and the symbol on it.
    static let disc: CGFloat = 36
    static let discSymbol: CGFloat = 17
    /// How wide a tab is, and the size of its symbol.
    static let tab: CGFloat = 64
    static let tabSymbol: CGFloat = 17
}

/// What grows with the text, as the stylesheet has it at Large, xxxLarge,
/// AX3 and AX5; a size between two of them is between their numbers.
struct Measures {
    /// A text style's size and the height of its line.
    struct Scale: Equatable {
        let size: CGFloat
        let line: CGFloat
    }

    /// The column of a row's spark or symbol.
    let lead: CGFloat
    /// The character of a spark.
    let leadSize: CGFloat
    let title2: Scale
    let body: Scale
    let subheadline: Scale

    /// The height of a line of Body, which a row's lead is centered on.
    var line: CGFloat { body.line }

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
        lead = between([20, 24, 32, 38])
        leadSize = between([30, 36, 48, 56])
        title2 = Scale(size: between([22, 28, 44, 56]), line: between([28, 34, 52, 66]))
        body = Scale(size: between([17, 23, 40, 53]), line: between([22, 29, 48, 62]))
        subheadline = Scale(size: between([15, 21, 36, 49]), line: between([20, 28, 43, 58]))
    }

    func scale(_ face: Typeface) -> Scale {
        switch face {
        case .title2, .title2Regular: title2
        case .headline, .body: body
        case .subheadline, .subheadlineSemibold: subheadline
        }
    }

    /// On a phone the system's own text style. A Mac's are smaller and
    /// don't grow, so there, where only tests run, it's drawn at the size a
    /// phone has.
    func font(_ face: Typeface) -> Font {
        let font = isPhone ? Font.system(face.style) : .system(size: scale(face).size)
        return font.weight(face.weight)
    }

    /// The face of a spark, in the terminal's cell.
    func spark(_ share: CGFloat = 1, isBold: Bool = true) -> Font {
        .custom(isBold ? "Menlo-Bold" : "Menlo-Regular", fixedSize: leadSize * share)
    }

    /// A spark beside a name in running text: Menlo draws them small.
    func spark(beside face: Typeface) -> Font {
        .custom("Menlo-Bold", fixedSize: scale(face).size * 1.4)
    }
}

extension EnvironmentValues {
    var measures: Measures {
        Measures(dynamicTypeSize)
    }
}

private struct SetIn: ViewModifier {
    let face: Typeface
    @Environment(\.measures) private var measures

    func body(content: Content) -> some View {
        content
            .font(measures.font(face))
            .lineHeight(.exact(points: measures.scale(face).line))
    }
}

extension View {
    /// Sets text in a style, each line as high as DESIGN.md says.
    func type(_ face: Typeface) -> some View {
        modifier(SetIn(face: face))
    }
}
