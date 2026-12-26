import SwiftUI

// The text styles, spaces and shapes of apps/ios/DESIGN.md, by its names. A
// view takes a number from here and never has one of its own. Tests hold them
// to that file's tables and to the mockups' stylesheet.

/// The system's text styles in DESIGN.md's weights.
enum Typeface: CaseIterable {
    /// A page's name.
    case title2
    case headline
    case body
    case subheadline
    /// A text button's.
    case subheadlineSemibold
    /// Forge's words under what they're about.
    case footnote
    /// What was written to be read: a project's instructions, a bot's reply.
    case reading

    fileprivate var style: Font.TextStyle {
        switch self {
        case .title2: .title2
        case .headline: .headline
        case .body, .reading: .body
        case .subheadline, .subheadlineSemibold: .subheadline
        case .footnote: .footnote
        }
    }

    fileprivate var weight: Font.Weight {
        switch self {
        case .title2: .bold
        case .headline, .subheadlineSemibold: .semibold
        case .body, .subheadline, .footnote, .reading: .regular
        }
    }

    /// The system's serif, New York, where words are read at length and for
    /// a page's name. Everything else is the sans.
    var isSerif: Bool {
        self == .reading || self == .title2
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
    /// Asks wait in a factory that isn't shown: the tray's square.
    static let elsewhere: CGFloat = 13
    static let meter: CGFloat = 6
    /// The prompt's height with one line.
    static let prompt: CGFloat = 56
    /// Over and under the prompt's words.
    static let promptWords: CGFloat = 11
    /// The disc of a button in the prompt, and the symbol on it.
    static let disc: CGFloat = 36
    static let discSymbol: CGFloat = 20
    /// How wide a tab is, and the size of its symbol.
    static let tab: CGFloat = 64
    static let tabSymbol: CGFloat = 26
    /// The lead's spark in its tab, and how far it's raised: Menlo draws it
    /// under the middle of its line.
    static let tabSpark: CGFloat = 44
    static let tabSparkRise: CGFloat = 3
    /// Where the dot stands in the lead's tab, from its top leading corner.
    static let tabDot = CGSize(width: 44, height: 8)
    /// What the system's bar puts between a button's edge and its label, and
    /// the room of the Waiting mark with what's around it, as iOS 27.3 has
    /// them.
    static let barButton: CGFloat = 10
    static let barMark: CGFloat = 80
    /// How wide the column of the facts' names is, in ems.
    static let factName: CGFloat = 4.6
    /// Over and under the words in your bubble, and how much of the screen's
    /// width it takes at most.
    static let bubbleWords: CGFloat = 10
    static let bubbleShare: CGFloat = 0.8
    /// What a line that's read, as a chat's is, is higher than a row's: 24
    /// for 22 at Large.
    static let chatLeading: CGFloat = 2
    /// Code in a line, against the text around it, and what a step acted on.
    static let codeShare: CGFloat = 0.9
    static let stepShare: CGFloat = 0.92
    /// How far a line of code that goes on is set in, two characters, in ems.
    static let codeHang: CGFloat = 1.2
    /// Over and under a table's cell.
    static let cell: CGFloat = 2
    /// The caret, in ems, the room before it, and how far it hangs under the
    /// line.
    static let caret = CGSize(width: 0.45, height: 1)
    static let caretRoom: CGFloat = 3
    static let caretCorner: CGFloat = 2
    static let caretDrop: CGFloat = 0.16
    /// How far a spark in running text hangs under the line, in ems.
    static let sparkDrop: CGFloat = 0.12
    /// A chip's sides, and from a mark to its words.
    static let chipSides: CGFloat = 14
    static let markRoom: CGFloat = 6
    /// The spark over a bot's page.
    static let bigSpark: CGFloat = 64
    /// How high its line is, in ems.
    static let bigSparkLine: CGFloat = 0.8
    /// How faint the arrow is on what opens something.
    static let opens: Double = 0.6
}

/// What grows with the text, as the stylesheet has it at Large, xxxLarge,
/// AX3 and AX5; a size between two of them is between their numbers.
struct Measures: Equatable {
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
    let footnote: Scale

    /// Whether Bold Text is on: each face is then the next heavier one.
    let isBold: Bool

    /// The height of a line of Body, which a row's lead is centered on.
    var line: CGFloat { body.line }

    init(_ size: DynamicTypeSize, isBold: Bool = false) {
        self.isBold = isBold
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
        footnote = Scale(size: between([13, 19, 33, 44]), line: between([18, 24, 40, 52]))
    }

    func scale(_ face: Typeface) -> Scale {
        switch face {
        case .title2: title2
        case .headline, .body: body
        case .reading: Scale(size: body.size, line: body.line + Fixed.chatLeading)
        case .subheadline, .subheadlineSemibold: subheadline
        case .footnote: footnote
        }
    }

    /// On a phone the system's own text style. A Mac's are smaller and
    /// don't grow, so there, where only tests run, it's drawn at the size a
    /// phone has.
    func font(_ face: Typeface) -> Font {
        font(face, face.weight)
    }

    /// A style's words that stand out in it: bold in Markdown, a heading.
    func strong(_ face: Typeface) -> Font {
        font(face, .semibold)
    }

    private func font(_ face: Typeface, _ weight: Font.Weight) -> Font {
        if face.isSerif {
            let font =
                isPhone
                ? Font.system(face.style, design: .serif)
                : .system(size: scale(face).size, design: .serif)
            return font.weight(weight)
        }
        Faces.register()
        let name = Faces.name(weight, isBold: isBold)
        // It grows as the system's text style does.
        return isPhone
            ? .custom(name, size: Measures(.large).scale(face).size, relativeTo: face.style)
            : .custom(name, fixedSize: scale(face).size)
    }

    /// The icons' font beside words of a style, an icon's square `share` of
    /// their size. It grows as they do.
    func icon(_ name: String, _ face: Typeface, share: CGFloat) -> Font {
        Faces.register()
        return isPhone
            ? .custom(name, size: Measures(.large).scale(face).size * share, relativeTo: face.style)
            : .custom(name, fixedSize: scale(face).size * share)
    }

    /// What a machine reads, as code and what a step acted on, in the
    /// system's monospaced face: the sans has none.
    func mono(_ face: Typeface, share: CGFloat = 1) -> Font {
        let font =
            isPhone
            ? Font.system(face.style, design: .monospaced)
            : .system(size: scale(face).size, design: .monospaced)
        return font.weight(face.weight).scaled(by: share)
    }

    /// The face of a spark, in the terminal's cell.
    func spark() -> Font {
        Self.spark(leadSize)
    }

    /// A spark beside a name in running text: Menlo draws them small.
    func spark(beside face: Typeface) -> Font {
        Self.spark(scale(face).size * Self.beside)
    }

    private static let beside: CGFloat = 1.4

    /// The same font, for its characters' shapes.
    static func menlo(beside size: CGFloat) -> CTFont {
        CTFontCreateWithName("Menlo-Bold" as CFString, size * beside, nil)
    }

    /// A spark of a size that doesn't grow.
    static func spark(_ size: CGFloat) -> Font {
        .custom("Menlo-Bold", fixedSize: size)
    }
}

extension EnvironmentValues {
    var measures: Measures {
        Measures(dynamicTypeSize, isBold: legibilityWeight == .bold)
    }
}

private struct SetIn: ViewModifier {
    let face: Typeface
    var more: CGFloat = 0
    @Environment(\.measures) private var measures

    func body(content: Content) -> some View {
        content
            .font(measures.font(face))
            .lineHeight(.exact(points: measures.scale(face).line + more))
    }
}

extension View {
    /// Sets text in a style, each line as high as DESIGN.md says.
    func type(_ face: Typeface) -> some View {
        modifier(SetIn(face: face))
    }

    /// Your words in a chat: in the sans, their lines as far apart as those
    /// of a bot's, which are `.reading`.
    func reads() -> some View {
        modifier(SetIn(face: .body, more: Fixed.chatLeading))
    }
}
