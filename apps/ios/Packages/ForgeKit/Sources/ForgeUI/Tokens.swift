import ForgeStore
import ForgeText
import SwiftUI

// The text styles, spaces and shapes of apps/ios/DESIGN.md, by its names. A
// view takes a number from here and never has one of its own. Tests hold them
// to that file's tables and to the mockups' stylesheet.

/// The system's text styles in DESIGN.md's weights.
enum Typeface: CaseIterable {
    /// The six digits of pairing, which a machine made.
    case largeTitle
    /// The one line of the welcome screen.
    case title1
    /// A page's name.
    case title2
    case title3
    case headline
    case body
    /// A command in an ask, which a machine reads.
    case callout
    case subheadline
    /// A text button's.
    case subheadlineSemibold
    /// Forge's words under what they're about.
    case footnote
    /// How many wait, on the Waiting tab.
    case caption
    /// What was written to be read: a project's instructions, a bot's reply.
    case reading

    fileprivate var style: Font.TextStyle {
        switch self {
        case .largeTitle: .largeTitle
        case .title1: .title
        case .title2: .title2
        case .title3: .title3
        case .headline: .headline
        case .body, .reading: .body
        case .callout: .callout
        case .subheadline, .subheadlineSemibold: .subheadline
        case .footnote: .footnote
        case .caption: .caption
        }
    }

    fileprivate var weight: Font.Weight {
        switch self {
        case .largeTitle, .title1, .title2: .bold
        case .title3, .headline, .subheadlineSemibold, .caption: .semibold
        case .body, .callout, .subheadline, .footnote, .reading: .regular
        }
    }

    /// Whether words that are stressed lean in it: where words are read at
    /// length. The sans has no italic of its own, so on a phone they lean only
    /// as far as the system makes them.
    var leans: Bool {
        self == .reading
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
    /// The column of a row's face or symbol.
    static let lead: CGFloat = 32
    /// How far the steps under a fold are set in.
    static let hang: CGFloat = 20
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
    static let factoryMenuMac: CGFloat = 264
    static let factoryMenuPhone: CGFloat = 288
    static let factoryMenuHeight: CGFloat = 540
    static let resultBubble: CGFloat = 300
    static let resultPreview = CGSize(width: 288, height: 198)
    static let resultInset: CGFloat = 6
    /// Something new in a chat.
    static let unread: CGFloat = 8
    /// Asks wait in a factory that isn't shown: the tray's square.
    static let elsewhere: CGFloat = 13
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
    /// Where the dot stands in the Bots tab, from its top leading corner.
    static let tabDot = CGSize(width: 44, height: 8)
    /// How many wait, on the Waiting tab: where it stands from the same
    /// corner, how high it is and at least as wide, and its sides.
    static let tabCount = CGSize(width: 36, height: 2)
    static let count: CGFloat = 18
    static let countSides: CGFloat = 5
    /// What the system's bar puts between a button's edge and its label, as
    /// iOS 27.3 has it.
    static let barButton: CGFloat = 10
    /// The column of a face in the list of bots.
    static let botLead: CGFloat = 40
    /// The least an ask's head measures, under its words' own top.
    static let askHead: CGFloat = 20
    /// The column of a line's number in a change, three digits, in ems.
    static let changeNumber: CGFloat = 1.8
    /// Left and right in an ask's box.
    static let boxSides: CGFloat = 14
    /// How large a button's symbol is, against its words, and how faint a
    /// button is that's off.
    static let buttonSymbol: CGFloat = 1.15
    static let off: Double = 0.4
    /// How high a skeleton's lead is, against its width, and how round what
    /// a skeleton draws is.
    static let skeletonLead: CGFloat = 0.875
    static let skeletonCorner: CGFloat = 6
    /// How wide the column of the facts' names is, in ems.
    static let factName: CGFloat = 4.6
    static let wideFactName: CGFloat = 6.2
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
    /// How far a face in running text hangs under the line: its middle is the
    /// capitals'.
    static func faceDrop(_ high: CGFloat, beside size: CGFloat) -> CGFloat {
        ((high - size * capitals) / 2).rounded()
    }
    private static let capitals: CGFloat = 0.7
    /// A chip's sides, and from a mark to its words.
    static let chipSides: CGFloat = 14
    static let usageBar: CGFloat = 5
    static let failedChipTint: Double = 0.13
    static let markRoom: CGFloat = 6
    /// How faint the arrow is on what opens something.
    static let opens: Double = 0.6
    /// Over what a first-run screen says, as a share of the screen's height.
    static let aloneTop: CGFloat = 0.18
    /// The symbol of such a screen, and one of the system's, which fills its
    /// square where the app's own leave room.
    static let aloneSymbol: CGFloat = 44
    static let aloneSystemSymbol: CGFloat = 36
    /// The app's mark: how wide it is, how round, and a pixel of
    /// the letter in it.
    static let mark: CGFloat = 88
    static let markCorner: CGFloat = 22
    static let markPixel: CGFloat = 4
    /// Between two digits of pairing, in ems.
    static let digitRoom: CGFloat = 0.06
    /// The least height of the field for the pairing code, and the most
    /// lines it grows to.
    static let codeField: CGFloat = 96
    static let codeLines = 6
    // Accessibility text on a project row always gets as many lines as it needs.
    static let projectNameLines = 1
    static let projectDetailLines = 2
    /// Leave the editor reachable even for a very long unknown mention.
    static let recipientLines = 2
    /// The square the camera looks through, the mark in each of its corners,
    /// how thick that is, and how far in it stands.
    static let finder: CGFloat = 264
    static let finderMark: CGFloat = 40
    static let finderLine: CGFloat = 4
    static let finderInset: CGFloat = 30
}

/// What the Mac app's window has of its own: its text is smaller than a
/// phone's, and a line that's read is no wider than is easy to read.
enum Desk {
    /// The widest a chat and a page are, with the margins at both sides: a
    /// line of text is then as long as is easy to read.
    static let page: CGFloat = 720
    /// Two pictures beside each other need more.
    static let results: CGFloat = page
    static let resultPicture: CGFloat = 332
    static let workPage: CGFloat = 800
    /// How wide a picture that isn't there yet is for its height.
    static let picture: CGFloat = 1.6
    /// The most a result's picture is high, so that a result fits in a window.
    static let pictureHigh: CGFloat = 360
    /// The least a lane of a board gets before the board scrolls sideways.
    static let lane: CGFloat = 200
    /// How many cards of a column show at first, and how many more each time.
    static let cards = 10
    /// How a card stands, beside it, and from how wide a page on.
    static let facts: CGFloat = 200
    static let factsFrom: CGFloat = 760
    /// The least room of something that was tried, beside the next one.
    static let check: CGFloat = 240
    /// The head over a page and the sidebar, a button in it, and the room of
    /// the window's own three.
    static let head: CGFloat = 34
    static let button: CGFloat = 28
    static let lights: CGFloat = 68
    /// A list with what's chosen in it beside it: what waits, documents, files.
    /// In a small window the list has that share of the page and no less than
    /// a lane.
    static let asks: CGFloat = 280
    static let asksShare: CGFloat = 0.38
    /// A sheet with rows of its own.
    static let sheet: CGFloat = 560
    /// The one thing in a window that has no factory yet.
    static let alone: CGFloat = 420
    /// The most the list of bots to pick from takes before it scrolls.
    static let picks: CGFloat = 380
    /// A code that a phone scans, and the light around it.
    static let code: CGFloat = 220
    static let codeRoom: CGFloat = 14
    /// A switch, and the room around its knob.
    static let switching = CGSize(width: 38, height: 22)
    static let switchRoom: CGFloat = 3
    /// How faint what's paused is.
    static let off: Double = 0.45
    /// The most of the list over the prompt that shows at once.
    static let offers: CGFloat = 320
    /// A command or a name in the list over the prompt, beside what it does,
    /// and in the glossary the letter before the words that begin with it.
    static let term: CGFloat = 170
    static let letter: CGFloat = 28
    /// The models to choose from, over the settings.
    static let models: CGFloat = 320
    /// An answer's height, and the sheet a text is changed in.
    static let answer: CGFloat = 32
    /// No click answers the ask that took another's place for that long.
    static let rest: Duration = .milliseconds(600)
    static let editor = CGSize(width: 720, height: 560)
    /// Cards of a bot that show at first, of each kind.
    static let few = 3
    /// A card beside its board.
    static let beside: (least: CGFloat, ideal: CGFloat, most: CGFloat) = (320, 400, 620)
    /// Thickness of a day's usage bar.
    static let bar: CGFloat = 4
    /// The room of a timeline's rail, its marks (at the day, at a thing of
    /// it, and where you are), and how high each stands.
    static let rail: CGFloat = 60
    static let tick: (
        day: CGFloat, small: CGFloat, here: CGFloat, high: CGFloat, apart: CGFloat, dayApart: CGFloat
    ) = (12, 6, 20, 2, 9, 22)
    /// A time at a timeline's side.
    static let clock: CGFloat = 38
    static let moves = Animation.smooth(duration: 0.2)
    static let sidebar: (least: CGFloat, ideal: CGFloat, most: CGFloat) = (200, 240, 320)
    static let leastWindow = CGSize(width: 760, height: 480)
    /// A line down a page, and the gap between rows that light up.
    static let divide: CGFloat = 2
    /// How much of the shade there is from the sidebar's top to its foot,
    /// and how much of the canvas is under it.
    static let shades: [Double] = [0.13, 0.05]
    static let held: Double = 0.32
    /// What stands before a sidebar's row, and how round it is.
    static let tile: CGFloat = 22
    static let tileCorner: CGFloat = 6
    /// A sidebar's row: how far its ground is from the sides, and how much of
    /// the text's color is in the chosen one's.
    static let rowSides: CGFloat = 8
    static let rowCorner: CGFloat = 8
    static let chosen: Double = 0.18
    /// A pixel of the app's letter over the sidebar.
    static let mark: CGFloat = 1
    /// An icon in a tile or a button: as large as Fluent drew it for.
    static let icon: CGFloat = 16
    /// What shows that the pointer is over something: how much of the text's
    /// color, how far its ground goes past the thing, as in every row, and how
    /// fast it comes and goes.
    static let over: Double = 0.1
    static let halo: CGFloat = 8
    static let quick = Animation.easeOut(duration: 0.12)
}

/// How large one pixel of a face is. It's a whole number of points, so that
/// its edges are sharp.
enum Pixel {
    /// Beside a name in running text, where alone it grows with the text.
    static let name: CGFloat = 2
    static let tab: CGFloat = 3
    /// A row's lead, and an ask's head.
    static let row: CGFloat = 4
    /// The list of bots.
    static let list: CGFloat = 5
    /// A bot's own page.
    static let page: CGFloat = 8

    /// What a state's mark has after it besides the space before its word.
    static let afterMark: CGFloat = 2

    /// One of a state's mark, whose widest is as wide as `size` or nearly.
    static func of(_ size: CGFloat) -> CGFloat {
        max(1, (size / CGFloat(PixelMark.across)).rounded())
    }
}

/// What grows with the text, as the stylesheet has it at Large, xxxLarge,
/// AX3 and AX5; a size between two of them is between their numbers.
struct Measures: Equatable {
    /// A text style's size and the height of its line.
    struct Scale: Equatable {
        let size: CGFloat
        let line: CGFloat
    }

    /// What a symbol in a row's lead is a share of.
    let leadSize: CGFloat
    let largeTitle: Scale
    let title1: Scale
    let title2: Scale
    let body: Scale
    let callout: Scale
    let subheadline: Scale
    let footnote: Scale
    let caption: Scale

    /// Whether Bold Text is on: each face is then the next heavier one.
    let isBold: Bool
    /// Whether it's the Mac app's window: the system's sans at a Mac's sizes.
    var isDesk = false

    /// In the Mac app's window, where no text size is set.
    static func desk(isBold: Bool) -> Measures { Measures(deskIsBold: isBold) }

    private init(deskIsBold isBold: Bool) {
        (self.isBold, isDesk) = (isBold, true)
        leadSize = 22
        largeTitle = Scale(size: 28, line: 34)
        title1 = Scale(size: 24, line: 30)
        title2 = Scale(size: 20, line: 26)
        body = Scale(size: 14, line: 20)
        callout = Scale(size: 13, line: 19)
        subheadline = Scale(size: 12.5, line: 17)
        footnote = Scale(size: 12, line: 16)
        caption = Scale(size: 11, line: 14)
    }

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
        leadSize = between([30, 36, 48, 56])
        largeTitle = Scale(size: between([34, 40, 52, 60]), line: between([41, 48, 61, 70]))
        title1 = Scale(size: between([28, 34, 48, 58]), line: between([34, 41, 57, 68]))
        title2 = Scale(size: between([22, 28, 44, 56]), line: between([28, 34, 52, 66]))
        body = Scale(size: between([17, 23, 40, 53]), line: between([22, 29, 48, 62]))
        callout = Scale(size: between([16, 22, 38, 51]), line: between([21, 28, 46, 60]))
        subheadline = Scale(size: between([15, 21, 36, 49]), line: between([20, 28, 43, 58]))
        footnote = Scale(size: between([13, 19, 33, 44]), line: between([18, 24, 40, 52]))
        caption = Scale(size: between([12, 18, 32, 43]), line: between([16, 23, 39, 51]))
    }

    func scale(_ face: Typeface) -> Scale {
        switch face {
        case .largeTitle: largeTitle
        case .title1: title1
        case .title2: title2
        case .title3: Scale(size: 20, line: 25)
        case .headline, .body: body
        case .reading: Scale(size: body.size, line: body.line + Fixed.chatLeading)
        case .callout: callout
        case .subheadline, .subheadlineSemibold: subheadline
        case .footnote: footnote
        case .caption: caption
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
        if isDesk { return .system(size: scale(face).size, weight: weight) }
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
            ? Font.system(face.style, design: .monospaced).weight(face.weight)
            : monoField(face)
        return font.scaled(by: share)
    }

    /// The same for a field that wraps. In one, iOS hyphenates a word longer
    /// than its line when the monospaced font is a text style's, and not when
    /// it's given by its size, which grows with the text just as well.
    func monoField(_ face: Typeface) -> Font {
        .system(size: scale(face).size, design: .monospaced).weight(face.weight)
    }

    /// One pixel of a bot's face beside its name.
    func pixel(beside face: Typeface) -> CGFloat {
        let grown = scale(face).size / Measures(.large).scale(face).size
        return max(Pixel.name, (Pixel.name * grown).rounded())
    }
}

extension EnvironmentValues {
    /// Whether it's in the Mac app's window, and not on a phone.
    @Entry var isDesk = false
    @Entry var device = Device.phone

    var measures: Measures {
        isDesk ? .desk(isBold: legibilityWeight == .bold) : Measures(dynamicTypeSize, isBold: legibilityWeight == .bold)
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
            .typesettingLanguage(.explicit(asWritten))
    }
}

/// No language at all. In one it knows, iOS puts a hyphen where a word is
/// longer than its line, and a path or a command then shows a character
/// that isn't in it. A sheet doesn't take this over from what's under it, so
/// it goes with each text's style.
private let asWritten = Locale.Language(identifier: "zxx")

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
